//! Conversão de documentos de texto (Word, LibreOffice Writer, PDF, RTF,
//! TXT, Markdown). Motor: LibreOffice instalado na máquina, chamado em
//! modo headless (`soffice --headless --convert-to ...`). Não existe
//! biblioteca Rust que converta esses formatos preservando formatação sem
//! depender de um programa externo — diferente do resto do app, este
//! módulo só funciona se o LibreOffice estiver instalado, e falha com uma
//! mensagem clara quando não está.
//!
//! Duas limitações conhecidas, verificadas empiricamente nesta versão do
//! LibreOffice, por isso não oferecidas:
//! - PDF como arquivo de ORIGEM: a importação de PDF para formato editável
//!   corrompe acentuação (dupla codificação UTF-8) e duplica conteúdo em
//!   caixas de texto. PDF continua disponível como formato de DESTINO.
//! - Markdown (.md) como DESTINO (exceto a partir de .txt): o filtro de
//!   exportação de Markdown do LibreOffice gera arquivo vazio.
//!
//! Markdown como ORIGEM funciona para todos os destinos: o importador de
//! Markdown do LibreOffice não interpreta a sintaxe (trata `#`/`**` como
//! texto literal), então o app converte o .md para HTML (`pulldown-cmark`)
//! e entrega esse HTML ao Writer. Entre .md e .txt é só cópia de conteúdo.
//!
//! O LibreOffice roda com uma CÓPIA do perfil do usuário (ver `PROFILE`),
//! nunca com o perfil real. Motivo, verificado empiricamente: quando o
//! atualizador automático do LibreOffice já baixou uma atualização,
//! qualquer `soffice --convert-to` abre o `updater.exe` (janela de
//! progresso + pedido de administrador) em vez de converter, e o
//! `soffice.exe` sai na hora com código 0 sem gerar arquivo nenhum. Sem
//! permissão de administrador a atualização falha e o ciclo se repete a
//! cada conversão. A cópia não leva a atualização pendente e tem a
//! atualização online desligada.
//!
//! Se o usuário nunca abriu o LibreOffice (o caso comum numa máquina
//! recém-instalada pela TI), não há perfil para copiar, e rodar sem
//! perfil é pior ainda: o LibreOffice cria um perfil novo com a
//! atualização ligada, baixa a atualização na primeira execução e abre o
//! `updater.exe` no lugar da conversão (verificado empiricamente). Nesse
//! caso o app cria um perfil mínimo que já nasce com a atualização
//! desligada; o resto do perfil o LibreOffice completa sozinho.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentFormat {
    Docx,
    Doc,
    Odt,
    Rtf,
    Txt,
    Pdf,
    Md,
}

impl DocumentFormat {
    fn from_str(s: &str) -> Result<Self> {
        match s.to_lowercase().as_str() {
            "docx" => Ok(DocumentFormat::Docx),
            "doc" => Ok(DocumentFormat::Doc),
            "odt" => Ok(DocumentFormat::Odt),
            "rtf" => Ok(DocumentFormat::Rtf),
            "txt" => Ok(DocumentFormat::Txt),
            "pdf" => Ok(DocumentFormat::Pdf),
            "md" => Ok(DocumentFormat::Md),
            other => Err(anyhow!("Formato de destino não suportado: {other}")),
        }
    }

    fn extension(&self) -> &'static str {
        match self {
            DocumentFormat::Docx => "docx",
            DocumentFormat::Doc => "doc",
            DocumentFormat::Odt => "odt",
            DocumentFormat::Rtf => "rtf",
            DocumentFormat::Txt => "txt",
            DocumentFormat::Pdf => "pdf",
            DocumentFormat::Md => "md",
        }
    }

    /// Nome de filtro explícito do LibreOffice. Necessário quando o nome
    /// do formato é ambíguo (ex: "doc" sozinho não diz se é o legado do
    /// Word 97 ou outra variante), ou quando o filtro padrão tem um
    /// comportamento errado — o filtro "Text" puro exporta na codificação
    /// do sistema (Windows-1252 nesta máquina), corrompendo acentuação;
    /// "Text (encoded):UTF8" força UTF-8, consistente com o resto do app.
    fn export_filter(&self) -> Option<&'static str> {
        match self {
            DocumentFormat::Doc => Some("MS Word 97"),
            DocumentFormat::Txt => Some("Text (encoded):UTF8"),
            _ => None,
        }
    }

    /// Filtro de exportação do Writer, sempre explícito. Usado quando a
    /// origem é HTML gerado a partir de Markdown: sem filtro explícito, o
    /// LibreOffice pode escolher o exportador do "Writer/Web" em vez do
    /// Writer comum.
    fn writer_export_filter(&self) -> &'static str {
        match self {
            DocumentFormat::Docx => "MS Word 2007 XML",
            DocumentFormat::Doc => "MS Word 97",
            DocumentFormat::Odt => "writer8",
            DocumentFormat::Rtf => "Rich Text Format",
            DocumentFormat::Txt => "Text (encoded):UTF8",
            DocumentFormat::Pdf => "writer_pdf_Export",
            DocumentFormat::Md => unreachable!("destino .md nunca passa pelo LibreOffice"),
        }
    }
}

pub fn supported_target_formats() -> Vec<&'static str> {
    vec!["docx", "doc", "odt", "rtf", "txt", "pdf", "md"]
}

pub fn is_engine_available() -> bool {
    find_libreoffice().is_some()
}

fn find_libreoffice() -> Option<PathBuf> {
    const CANDIDATES: &[&str] = &[
        r"C:\Program Files\LibreOffice\program\soffice.exe",
        r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
    ];
    CANDIDATES
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
}

/// Tempo máximo de uma conversão. Documentos de texto comuns levam poucos
/// segundos; passar disso significa que o LibreOffice travou (assistente
/// de primeira execução, diálogo inesperado), e o app não pode ficar
/// esperando para sempre.
const CONVERSION_TIMEOUT: Duration = Duration::from_secs(120);

/// Perfil do LibreOffice usado pelo app durante a sessão.
///
/// - É uma cópia do perfil real (`%APPDATA%\LibreOffice\4\user`), não um
///   perfil vazio: perfil novo dispara o assistente de primeira execução,
///   que em modo headless trava sem nenhuma janela para fechar.
/// - Fica numa pasta própria, então não disputa o perfil com um
///   LibreOffice que o usuário tenha aberto, e não enxerga a pasta
///   `updates` do perfil real (onde fica a atualização pendente).
/// - Tem a atualização online desligada, para o próprio processo de
///   conversão não baixar uma atualização nova para dentro da cópia.
///
/// O `Mutex` também serializa as conversões: duas chamadas simultâneas com
/// o mesmo perfil fariam a segunda ser repassada à instância da primeira,
/// e o `soffice.exe` dela sairia antes do arquivo existir.
static PROFILE: Mutex<Option<PathBuf>> = Mutex::new(None);

fn user_profile_source() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    let dir = PathBuf::from(appdata).join("LibreOffice").join("4").join("user");
    dir.join("registrymodifications.xcu").exists().then_some(dir)
}

/// Configuração de um perfil novo: só o esqueleto do
/// `registrymodifications.xcu`, que recebe as chaves de atualização
/// desligada em `disable_updates_in_xcu`.
const EMPTY_XCU: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8"?>"#,
    "\n",
    r#"<oor:items xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:oor="http://openoffice.org/2001/registry">"#,
    "\n",
    "</oor:items>\n",
);

/// Cria o perfil do LibreOffice para esta sessão do app: uma cópia do
/// perfil do usuário ou, se ele não existir, um perfil mínimo novo. Em
/// ambos a atualização fica desligada. Retorna a pasta a ser passada em
/// `-env:UserInstallation` (a que CONTÉM a subpasta `user`).
fn prepare_profile(source_user_dir: Option<&Path>) -> Result<PathBuf> {
    const PREFIX: &str = "arquivox_lo_profile_";
    let temp = std::env::temp_dir();

    // Cópias de sessões anteriores nunca são apagadas ao fechar o app (não
    // há gancho confiável de encerramento), então são limpas aqui. O app é
    // de instância única, logo nenhuma delas está em uso; se alguma
    // estiver presa por um soffice órfão, a remoção falha e fica para a
    // próxima sessão.
    if let Ok(entries) = std::fs::read_dir(&temp) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(PREFIX) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    let root = temp.join(format!("{PREFIX}{}", std::process::id()));
    write_profile(&root, source_user_dir)?;
    Ok(root)
}

/// Escreve em `root/user` o perfil copiado de `source_user_dir` (ou um
/// perfil mínimo novo) com a atualização desligada.
fn write_profile(root: &Path, source_user_dir: Option<&Path>) -> Result<()> {
    let user_dir = root.join("user");
    let xcu = user_dir.join("registrymodifications.xcu");
    let original = match source_user_dir {
        Some(source) => {
            copy_dir(source, &user_dir)
                .map_err(|e| anyhow!("Falha ao preparar o perfil do LibreOffice: {e}"))?;
            std::fs::read_to_string(&xcu)
                .map_err(|e| anyhow!("Falha ao ler o perfil do LibreOffice: {e}"))?
        }
        None => {
            std::fs::create_dir_all(&user_dir)
                .map_err(|e| anyhow!("Falha ao preparar o perfil do LibreOffice: {e}"))?;
            EMPTY_XCU.to_string()
        }
    };
    std::fs::write(&xcu, disable_updates_in_xcu(&original))
        .map_err(|e| anyhow!("Falha ao ajustar o perfil do LibreOffice: {e}"))?;
    Ok(())
}

/// A cópia do perfil ainda existe e tem configuração (não foi apagada por
/// uma limpeza do %TEMP% durante a sessão).
fn profile_is_usable(root: &Path) -> bool {
    root.join("user").join("registrymodifications.xcu").exists()
}

/// Remove a pasta `updates` da cópia do perfil, se existir. É ali (ao lado
/// da subpasta `user`, não dentro dela) que o LibreOffice guarda uma
/// atualização baixada; com `update.status` pendente, o `soffice` abre o
/// `updater.exe` em vez de converter. A cópia nasce sem essa pasta e com a
/// atualização desligada, então ela não deveria aparecer — a remoção a
/// cada conversão é só uma garantia barata.
fn clear_pending_update(root: &Path) {
    let updates = root.join("updates");
    if updates.exists() {
        let _ = std::fs::remove_dir_all(&updates);
    }
}

/// Pastas do perfil que não fazem diferença para converter e podem ser
/// grandes (cópias de segurança de documentos, arquivos temporários).
const SKIPPED_PROFILE_DIRS: &[&str] = &["backup", "temp"];

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            let skipped = SKIPPED_PROFILE_DIRS
                .iter()
                .any(|d| name.to_string_lossy().eq_ignore_ascii_case(d));
            if !skipped {
                copy_dir(&entry.path(), &to.join(&name))?;
            }
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to.join(&name))?;
        }
    }
    Ok(())
}

/// Desliga as duas formas de atualização do LibreOffice no
/// `registrymodifications.xcu`: o atualizador que aplica a atualização
/// sozinho (`Office.Update/Update/Enabled`) e a verificação periódica de
/// versão nova (`Jobs/UpdateCheck/AutoCheckEnabled`). Linhas que já
/// definiam essas chaves são removidas antes, para não haver valor
/// duplicado. O arquivo tem um `<item>` por linha.
fn disable_updates_in_xcu(xcu: &str) -> String {
    const UPDATE_PATH: &str = r#"oor:path="/org.openoffice.Office.Update/Update""#;
    const CHECK_PATH: &str = r#"oor:path="/org.openoffice.Office.Jobs/Jobs/org.openoffice.Office.Jobs:Job['UpdateCheck']/Arguments""#;
    const OVERRIDES: &str = concat!(
        r#"<item oor:path="/org.openoffice.Office.Update/Update"><prop oor:name="Enabled" oor:op="fuse"><value>false</value></prop></item>"#,
        "\n",
        r#"<item oor:path="/org.openoffice.Office.Jobs/Jobs/org.openoffice.Office.Jobs:Job['UpdateCheck']/Arguments"><prop oor:name="AutoCheckEnabled" oor:op="fuse" oor:type="xs:boolean"><value>false</value></prop></item>"#,
        "\n",
    );

    let mut out = String::with_capacity(xcu.len() + OVERRIDES.len());
    for line in xcu.split_inclusive('\n') {
        let overridden = (line.contains(UPDATE_PATH) && line.contains(r#"oor:name="Enabled""#))
            || (line.contains(CHECK_PATH) && line.contains(r#"oor:name="AutoCheckEnabled""#));
        if overridden {
            continue;
        }
        if line.trim_start().starts_with("</oor:items>") {
            out.push_str(OVERRIDES);
        }
        out.push_str(line);
    }
    out
}

/// Converte para URL `file:///` (formato exigido por `-env:UserInstallation`),
/// codificando o que não for seguro numa URL (espaços, acentos).
fn path_to_file_url(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file:///");
    for b in raw.trim_start_matches('/').bytes() {
        if b.is_ascii_alphanumeric() || b"/:-._~".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

/// Executa o LibreOffice com tempo limite. Em caso de estouro o processo é
/// encerrado e a conversão falha com mensagem clara.
fn run_with_timeout(mut cmd: Command) -> Result<std::process::Output> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow!("Falha ao executar o LibreOffice: {e}"))?;

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > CONVERSION_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(anyhow!(
                    "O LibreOffice não respondeu em {} segundos e a conversão foi cancelada.",
                    CONVERSION_TIMEOUT.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(anyhow!("Falha ao acompanhar o LibreOffice: {e}")),
        }
    }
    child
        .wait_with_output()
        .map_err(|e| anyhow!("Falha ao ler a saída do LibreOffice: {e}"))
}

/// Converte um documento de texto para o formato de destino. Retorna o
/// caminho completo do arquivo gerado.
pub fn convert_document(input_path: &str, output_dir: &str, target: &str) -> Result<String> {
    let input = Path::new(input_path);
    if !input.exists() {
        return Err(anyhow!("Arquivo de origem não encontrado: {input_path}"));
    }

    let source_ext = input
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let target_format = DocumentFormat::from_str(target)?;
    let target_is_plain_text = matches!(target_format, DocumentFormat::Md | DocumentFormat::Txt);

    // Entre .md e .txt é só cópia de conteúdo (Markdown é texto puro).
    if (source_ext == "md" && target_is_plain_text)
        || (source_ext == "txt" && target_format == DocumentFormat::Md)
    {
        return convert_plain_text(input, output_dir, target_format);
    }

    if target_format == DocumentFormat::Md {
        return Err(anyhow!(
            "Conversão para Markdown (.md) só é possível a partir de texto puro (.txt) \
             nesta versão: o filtro de Markdown do LibreOffice gera arquivo vazio."
        ));
    }

    if source_ext == "pdf" {
        return Err(anyhow!(
            "Conversão a partir de PDF não é suportada nesta versão: a importação de PDF \
             corrompe acentuação e duplica conteúdo neste motor. PDF continua disponível \
             como formato de destino."
        ));
    }

    let soffice = find_libreoffice().ok_or_else(|| {
        anyhow!(
            "LibreOffice não encontrado nesta máquina. Instale o LibreOffice \
             (https://www.libreoffice.org/) para converter documentos de texto."
        )
    })?;

    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("arquivo_convertido");
    let ext = target_format.extension();
    let final_path = Path::new(output_dir).join(format!("{stem}-{ext}.{ext}"));

    // O LibreOffice escolhe o nome de saída sozinho (stem original + nova
    // extensão) e não deixa escolher outro — por isso convertemos para uma
    // pasta temporária isolada e depois movemos/renomeamos pro nome final
    // no padrão do resto do app (evita qualquer colisão com um arquivo já
    // existente na pasta de destino, e evita sobrescrever o original
    // quando a extensão de origem e destino coincidem).
    let temp_dir = std::env::temp_dir().join(format!(
        "arquivox_doc_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&temp_dir)
        .map_err(|e| anyhow!("Falha ao preparar conversão: {e}"))?;

    // Markdown vira HTML (pulldown-cmark) e o LibreOffice importa esse
    // HTML como documento do Writer. O HTML fica numa subpasta com o mesmo
    // nome-base do .md, para o arquivo gerado sair com o nome esperado.
    let (lo_input, import_filter, export_filter) = if source_ext == "md" {
        let markdown =
            std::fs::read_to_string(input).map_err(|e| anyhow!("Falha ao ler o arquivo: {e}"))?;
        let base_dir = input.parent().unwrap_or(Path::new("."));
        let html_dir = temp_dir.join("origem");
        let html_path = html_dir.join(format!("{stem}.html"));
        std::fs::create_dir_all(&html_dir)
            .and_then(|_| std::fs::write(&html_path, markdown_to_html(&markdown, base_dir)))
            .map_err(|e| anyhow!("Falha ao preparar conversão: {e}"))?;
        (
            html_path,
            Some("HTML (StarWriter)"),
            Some(target_format.writer_export_filter()),
        )
    } else {
        (input.to_path_buf(), None, target_format.export_filter())
    };

    let convert_to_arg = match export_filter {
        Some(filter) => format!("{ext}:{filter}"),
        None => ext.to_string(),
    };

    // Segura o perfil durante toda a execução (serializa as conversões).
    // Um Mutex envenenado só significa que uma conversão anterior entrou
    // em pânico; o perfil continua utilizável.
    let mut profile = PROFILE.lock().unwrap_or_else(|e| e.into_inner());
    // A cópia é refeita se sumiu no meio da sessão (limpeza do %TEMP%):
    // apontar `-env:UserInstallation` para uma pasta vazia faria o
    // LibreOffice criar um perfil novo e travar no assistente de primeira
    // execução.
    let root = match profile.as_ref() {
        Some(root) if profile_is_usable(root) => root.clone(),
        _ => {
            let root = prepare_profile(user_profile_source().as_deref())?;
            *profile = Some(root.clone());
            root
        }
    };
    clear_pending_update(&root);

    let mut cmd = Command::new(&soffice);
    cmd.arg(format!("-env:UserInstallation={}", path_to_file_url(&root)));
    cmd.arg("--headless").arg("--norestore");
    if let Some(filter) = import_filter {
        cmd.arg(format!("--infilter={filter}"));
    }
    cmd.arg("--convert-to")
        .arg(&convert_to_arg)
        .arg("--outdir")
        .arg(&temp_dir)
        .arg(&lo_input);
    let output = run_with_timeout(cmd);
    drop(profile);
    let output = output.inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&temp_dir);
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err(anyhow!("LibreOffice falhou ao converter: {stderr}"));
    }

    let generated = temp_dir.join(format!("{stem}.{ext}"));
    if !generated.exists() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err(anyhow!(
            "O LibreOffice terminou sem gerar o arquivo convertido. Se uma janela de \
             atualização do LibreOffice apareceu, feche-a e tente de novo. Saída do \
             LibreOffice: {stdout}"
        ));
    }

    std::fs::rename(&generated, &final_path)
        .or_else(|_| std::fs::copy(&generated, &final_path).map(|_| ()))
        .map_err(|e| anyhow!("Falha ao mover o arquivo convertido: {e}"))?;
    let _ = std::fs::remove_dir_all(&temp_dir);

    if target_format == DocumentFormat::Txt {
        strip_utf8_bom(&final_path)?;
    }

    Ok(final_path.to_string_lossy().to_string())
}

/// O filtro "Text (encoded):UTF8" do LibreOffice grava um BOM (marca de
/// ordem de bytes) no início do arquivo. É tecnicamente válido, mas
/// aparece como caractere estranho em alguns editores — removido aqui
/// pra manter o .txt gerado idêntico ao que se espera de um TXT comum.
fn strip_utf8_bom(path: &Path) -> Result<()> {
    const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];
    let bytes = std::fs::read(path).map_err(|e| anyhow!("Falha ao ler arquivo gerado: {e}"))?;
    if bytes.starts_with(&BOM) {
        std::fs::write(path, &bytes[BOM.len()..])
            .map_err(|e| anyhow!("Falha ao limpar arquivo gerado: {e}"))?;
    }
    Ok(())
}

/// Gera um documento HTML completo a partir de Markdown, no formato que o
/// importador HTML do Writer entende bem.
///
/// - HTML cru dentro do Markdown vira texto literal: um .md recebido de
///   fora não consegue embutir scripts, iframes ou formulários no
///   documento que o LibreOffice vai abrir.
/// - Tabelas recebem borda via atributo (o importador ignora boa parte
///   do CSS de borda).
/// - `<base>` aponta para a pasta do .md, para imagens com caminho
///   relativo continuarem sendo encontradas.
fn markdown_to_html(markdown: &str, base_dir: &Path) -> String {
    use pulldown_cmark::{html, Event, Options, Parser};

    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    let parser = Parser::new_ext(markdown, options).map(|event| match event {
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        other => other,
    });
    let mut body = String::new();
    html::push_html(&mut body, parser);
    let body = body.replace("<table>", r#"<table border="1" cellpadding="6" cellspacing="0">"#);

    let base = path_to_file_url(base_dir);
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\">\
         <base href=\"{base}/\">\
         <style>body {{ font-family: 'Liberation Sans', Arial, sans-serif; }} \
         code, pre {{ font-family: 'Liberation Mono', Consolas, monospace; }}</style>\
         </head><body>\n{body}</body></html>\n"
    )
}

fn convert_plain_text(
    input: &Path,
    output_dir: &str,
    target_format: DocumentFormat,
) -> Result<String> {
    let content =
        std::fs::read_to_string(input).map_err(|e| anyhow!("Falha ao ler o arquivo: {e}"))?;
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("arquivo_convertido");
    let ext = target_format.extension();
    let output_path = Path::new(output_dir).join(format!("{stem}-{ext}.{ext}"));
    std::fs::write(&output_path, content)
        .map_err(|e| anyhow!("Falha ao salvar o arquivo: {e}"))?;

    Ok(output_path.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("arquivox_document_test_{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // Os testes que dependem do LibreOffice só rodam de verdade se ele
    // estiver instalado na máquina que compila/testa o projeto - são
    // pulados (não falham) quando não está, já que esse é um requisito
    // externo explícito deste módulo, não um bug a ser corrigido em CI.

    #[test]
    fn converte_txt_para_docx_e_volta_se_libreoffice_disponivel() {
        if !is_engine_available() {
            eprintln!("LibreOffice não encontrado, pulando teste");
            return;
        }

        let dir = make_test_dir("roundtrip");
        let txt_path = dir.join("origem.txt");
        std::fs::write(&txt_path, "Conteúdo de teste em português, com acentuação.").unwrap();

        let docx_out =
            convert_document(txt_path.to_str().unwrap(), dir.to_str().unwrap(), "docx").unwrap();
        assert!(Path::new(&docx_out).exists());

        let txt_back = convert_document(&docx_out, dir.to_str().unwrap(), "txt").unwrap();
        let content = std::fs::read_to_string(&txt_back).unwrap();
        assert!(content.contains("Conteúdo de teste"));
    }

    #[test]
    fn perfil_copiado_tem_atualizacao_desligada_sem_duplicar_chaves() {
        let xcu = concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<oor:items xmlns:oor=\"http://openoffice.org/2001/registry\">\n",
            r#"<item oor:path="/org.openoffice.Office.Update/Update"><prop oor:name="Enabled" oor:op="fuse"><value>true</value></prop></item>"#,
            "\n",
            r#"<item oor:path="/org.openoffice.Office.Update/Update"><prop oor:name="UpdateRunning" oor:op="fuse"><value>false</value></prop></item>"#,
            "\n",
            r#"<item oor:path="/org.openoffice.Office.Jobs/Jobs/org.openoffice.Office.Jobs:Job['UpdateCheck']/Arguments"><prop oor:name="AutoCheckEnabled" oor:op="fuse" oor:type="xs:boolean"><value>true</value></prop></item>"#,
            "\n",
            "</oor:items>\n",
        );
        let out = disable_updates_in_xcu(xcu);

        assert_eq!(out.matches(r#"oor:name="Enabled""#).count(), 1);
        assert_eq!(out.matches(r#"oor:name="AutoCheckEnabled""#).count(), 1);
        assert!(!out.contains("<value>true</value>"));
        assert!(out.contains(r#"oor:name="UpdateRunning""#), "chaves não relacionadas ficam intactas");
        assert!(out.trim_end().ends_with("</oor:items>"));
    }

    #[test]
    fn copia_do_perfil_perde_atualizacao_pendente_e_e_refeita_se_sumir() {
        let root = make_test_dir("perfil_updates");
        assert!(!profile_is_usable(&root), "pasta sem perfil não pode ser usada");

        std::fs::create_dir_all(root.join("user")).unwrap();
        std::fs::write(root.join("user").join("registrymodifications.xcu"), "<oor:items/>").unwrap();
        let pending = root.join("updates").join("0");
        std::fs::create_dir_all(&pending).unwrap();
        std::fs::write(pending.join("update.status"), "pending-service").unwrap();

        assert!(profile_is_usable(&root));
        clear_pending_update(&root);
        assert!(!root.join("updates").exists());
        assert!(profile_is_usable(&root), "o perfil em si fica intacto");
    }

    /// Usuário que nunca abriu o LibreOffice: o perfil criado do zero
    /// precisa converter já na primeira execução, sem baixar atualização
    /// (com perfil novo padrão, o LibreOffice abre o `updater.exe` e não
    /// gera o arquivo).
    #[test]
    fn perfil_novo_converte_sem_baixar_atualizacao_se_libreoffice_disponivel() {
        let Some(soffice) = find_libreoffice() else {
            eprintln!("LibreOffice não encontrado, pulando teste");
            return;
        };
        let dir = make_test_dir("perfil_novo");
        let root = dir.join("perfil");
        write_profile(&root, None).unwrap();
        let xcu = std::fs::read_to_string(root.join("user").join("registrymodifications.xcu"))
            .unwrap();
        assert!(xcu.contains(r#"oor:name="Enabled""#) && xcu.contains("AutoCheckEnabled"));

        let txt = dir.join("origem.txt");
        std::fs::write(&txt, "Primeira conversão de um usuário novo.").unwrap();
        let mut cmd = Command::new(&soffice);
        cmd.arg(format!("-env:UserInstallation={}", path_to_file_url(&root)))
            .args(["--headless", "--norestore", "--convert-to", "pdf", "--outdir"])
            .arg(&dir)
            .arg(&txt);
        run_with_timeout(cmd).unwrap();

        let pdf = std::fs::read(dir.join("origem.pdf")).expect("primeira conversão não gerou o PDF");
        assert!(pdf.starts_with(b"%PDF"));
        assert!(!root.join("updates").exists(), "perfil novo baixou atualização");
    }

    #[test]
    fn url_do_perfil_codifica_espacos_e_acentos() {
        let url = path_to_file_url(Path::new(r"C:\Users\José Silva\Temp\perfil"));
        assert_eq!(url, "file:///C:/Users/Jos%C3%A9%20Silva/Temp/perfil");
    }

    #[test]
    fn rejeita_pdf_como_origem_com_mensagem_clara() {
        let dir = make_test_dir("pdf_source");
        let fake_pdf = dir.join("origem.pdf");
        std::fs::write(&fake_pdf, b"%PDF-1.4 conteudo falso").unwrap();

        let err = convert_document(fake_pdf.to_str().unwrap(), dir.to_str().unwrap(), "docx")
            .unwrap_err();
        assert!(err.to_string().contains("PDF"));
    }

    #[test]
    fn markdown_converte_para_e_de_txt() {
        let dir = make_test_dir("markdown");
        let md_path = dir.join("origem.md");
        std::fs::write(&md_path, "# Título\n\nTexto.").unwrap();

        let txt_out =
            convert_document(md_path.to_str().unwrap(), dir.to_str().unwrap(), "txt").unwrap();
        assert!(Path::new(&txt_out).exists());

        let md_back =
            convert_document(&txt_out, dir.to_str().unwrap(), "md").unwrap();
        let content = std::fs::read_to_string(&md_back).unwrap();
        assert!(content.contains("Título"));
    }

    #[test]
    fn markdown_vira_html_com_formatacao_e_sem_html_cru() {
        let html = markdown_to_html(
            "# Título\n\nTexto em **negrito**.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n<script>alert(1)</script>\n",
            Path::new(r"C:\docs"),
        );
        assert!(html.contains("<h1>Título</h1>"));
        assert!(html.contains("<strong>negrito</strong>"));
        assert!(html.contains(r#"<table border="1""#));
        assert!(!html.contains("<script>"), "HTML cru do .md não pode passar adiante");
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains(r#"<base href="file:///C:/docs/">"#));
    }

    #[test]
    fn markdown_converte_para_formatos_com_formatacao_se_libreoffice_disponivel() {
        if !is_engine_available() {
            eprintln!("LibreOffice não encontrado, pulando teste");
            return;
        }

        let dir = make_test_dir("markdown_rich");
        let md_path = dir.join("origem.md");
        std::fs::write(
            &md_path,
            "# Relatório\n\nTexto em **negrito**, com acentuação.\n\n- item 1\n- item 2\n",
        )
        .unwrap();
        let out = |fmt: &str| {
            convert_document(md_path.to_str().unwrap(), dir.to_str().unwrap(), fmt)
                .unwrap_or_else(|e| panic!("md -> {fmt} falhou: {e}"))
        };

        for (fmt, signature) in [
            ("pdf", &b"%PDF"[..]),
            ("odt", &b"PK"[..]),
            ("rtf", &b"{\\rtf"[..]),
            ("doc", &b"\xD0\xCF\x11\xE0"[..]),
        ] {
            let bytes = std::fs::read(out(fmt)).unwrap();
            assert!(bytes.starts_with(signature), "md -> {fmt} gerou arquivo inválido");
        }

        // No DOCX dá para conferir que a formatação virou formatação de
        // verdade (título e negrito), e não `#`/`**` literais.
        let docx = std::fs::File::open(out("docx")).unwrap();
        let mut zip = zip::ZipArchive::new(docx).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml)
            .unwrap();
        assert!(xml.contains("Relatório") && xml.contains("acentuação"));
        assert!(!xml.contains("**") && !xml.contains("# "), "sintaxe Markdown ficou literal");
        // O Writer marca o negrito com o estilo de caractere "Strong".
        assert!(
            xml.contains(r#"<w:rStyle w:val="Strong"/>"#) || xml.contains("<w:b/>"),
            "negrito se perdeu"
        );
        assert!(xml.contains(r#"<w:pStyle w:val="Heading1"/>"#), "título virou parágrafo comum");
        assert!(xml.contains("<w:numPr>"), "lista virou parágrafos comuns");
    }

    #[test]
    fn rejeita_conversao_para_markdown_a_partir_de_formato_rico() {
        let dir = make_test_dir("para_markdown");
        let docx_path = dir.join("origem.docx");
        std::fs::write(&docx_path, b"PK conteudo falso").unwrap();

        let err = convert_document(docx_path.to_str().unwrap(), dir.to_str().unwrap(), "md")
            .unwrap_err();
        assert!(err.to_string().contains("Markdown"));
    }
}
