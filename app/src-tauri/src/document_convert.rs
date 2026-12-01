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
//! - Markdown (.md): o filtro de exportação do LibreOffice gera arquivo
//!   vazio, e a importação não interpreta a sintaxe (trata `#`/`**` como
//!   texto literal). Por isso `.md` só converte de/para `.txt` (cópia de
//!   conteúdo, já que markdown é texto puro válido), nunca para/de
//!   DOCX/DOC/ODT/RTF/PDF com formatação real.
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

/// Cria a cópia do perfil para esta sessão do app. Retorna a pasta a ser
/// passada em `-env:UserInstallation` (a que CONTÉM a subpasta `user`).
fn prepare_profile(source_user_dir: &Path) -> Result<PathBuf> {
    let root = std::env::temp_dir().join(format!("arquivox_lo_profile_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let user_dir = root.join("user");
    copy_dir(source_user_dir, &user_dir)
        .map_err(|e| anyhow!("Falha ao preparar o perfil do LibreOffice: {e}"))?;

    let xcu = user_dir.join("registrymodifications.xcu");
    let original = std::fs::read_to_string(&xcu)
        .map_err(|e| anyhow!("Falha ao ler o perfil do LibreOffice: {e}"))?;
    std::fs::write(&xcu, disable_updates_in_xcu(&original))
        .map_err(|e| anyhow!("Falha ao ajustar o perfil do LibreOffice: {e}"))?;

    Ok(root)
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

    // Markdown só tem conversão real (sem perda, sem inventar formatação)
    // de/para texto puro — ver limitações no topo do arquivo.
    if source_ext == "md" || target_format == DocumentFormat::Md {
        return convert_plain_text(input, &source_ext, output_dir, target_format);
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

    let convert_to_arg = match target_format.export_filter() {
        Some(filter) => format!("{ext}:{filter}"),
        None => ext.to_string(),
    };

    // Segura o perfil durante toda a execução (serializa as conversões).
    // Um Mutex envenenado só significa que uma conversão anterior entrou
    // em pânico; o perfil continua utilizável.
    let mut profile = PROFILE.lock().unwrap_or_else(|e| e.into_inner());
    if profile.is_none() {
        // Sem perfil do usuário (LibreOffice nunca aberto nesta conta) não
        // há o que copiar: segue com o perfil padrão, como antes.
        if let Some(source) = user_profile_source() {
            *profile = Some(prepare_profile(&source)?);
        }
    }

    let mut cmd = Command::new(&soffice);
    if let Some(root) = profile.as_ref() {
        cmd.arg(format!("-env:UserInstallation={}", path_to_file_url(root)));
    }
    cmd.arg("--headless")
        .arg("--norestore")
        .arg("--convert-to")
        .arg(&convert_to_arg)
        .arg("--outdir")
        .arg(&temp_dir)
        .arg(input);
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

fn convert_plain_text(
    input: &Path,
    source_ext: &str,
    output_dir: &str,
    target_format: DocumentFormat,
) -> Result<String> {
    let source_is_plain_text = source_ext == "md" || source_ext == "txt";
    let target_is_plain_text =
        target_format == DocumentFormat::Md || target_format == DocumentFormat::Txt;

    if !source_is_plain_text || !target_is_plain_text {
        return Err(anyhow!(
            "Markdown (.md) só converte de/para texto puro (.txt) nesta versão: o filtro de \
             formatação do LibreOffice para Markdown não funciona de forma confiável \
             (exportação gera arquivo vazio, importação não interpreta a sintaxe)."
        ));
    }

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
    fn markdown_rejeita_conversao_com_formatacao_real() {
        let dir = make_test_dir("markdown_rich");
        let md_path = dir.join("origem.md");
        std::fs::write(&md_path, "# Título\n\nTexto.").unwrap();

        let err = convert_document(md_path.to_str().unwrap(), dir.to_str().unwrap(), "docx")
            .unwrap_err();
        assert!(err.to_string().contains("Markdown"));
    }
}
