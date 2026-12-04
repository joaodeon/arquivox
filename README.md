# arquivoX

Conversor e compactador de arquivos para Windows, 100% local, operado por gestos: arraste um ou mais arquivos, segure uma tecla, solte sobre o formato ou a ação desejada. Sem upload, sem internet, sem instalar nada além do próprio app.

Inspirado no [Tangerine](https://tangerineformac.com/) (macOS), recriado do zero para Windows.

## Motivação

Converter um arquivo isolado — uma imagem escaneada, uma planilha exportada de outro sistema — normalmente significa abrir um site de conversão online, fazer upload do arquivo, esperar, baixar o resultado e apagar os rastros. Isso é lento, depende de internet, e no caso de documentos institucionais levanta uma questão simples: **por que um arquivo que pode conter informação sensível precisa sair da máquina só para mudar de formato?**

O arquivoX resolve isso localmente. Toda conversão e compactação roda no seu computador, nenhum arquivo é enviado a lugar nenhum. O fluxo foi pensado para ser mais rápido que abrir qualquer site: você já está arrastando o arquivo (para anexar em um e-mail, por exemplo) — basta segurar uma tecla a mais.

## Como funciona

1. Arraste um ou mais arquivos no Explorer ou na Área de Trabalho (funciona em qualquer lugar do sistema, não só dentro do app) — selecione vários com Ctrl+clique ou Shift+clique normalmente, como de costume.
2. **Enquanto já está arrastando** (o cursor precisa ter se movido um pouco, não é só clicar), segure **Shift** para abrir o menu de conversão de formato, ou **Ctrl** para compactar em ZIP.
3. Solte sobre a fatia desejada. O resultado aparece na mesma pasta dos arquivos originais — os arquivos de origem nunca são sobrescritos ou movidos.

Cada etapa tem um retorno sonoro curto e suave (ver *Feedback sonoro* abaixo), para que dê para acompanhar o gesto sem olhar para a roda.

O app roda em segundo plano (ícone na bandeja do sistema) para que o gesto funcione a qualquer momento, mesmo com a janela principal fechada, e abre sozinho com o Windows (pode ser desligado a qualquer momento pelo menu da bandeja).

## Funcionalidades

**Conversão de imagens** (Shift)
JPG, PNG, WebP, TIFF, AVIF, BMP, PDF (saída) e SVG (entrada), com conversão entre todos os formatos de imagem.

**Conversão de planilhas** (Shift)
CSV, TSV, XLSX, XLS, XLSB e ODS como entrada; CSV e XLSX como saída. Células que começam com `=`, `+`, `-` ou `@` na origem são neutralizadas ao exportar para CSV, para não virarem fórmulas executáveis ao reabrir no Excel (proteção contra planilhas de fontes externas).

**Conversão de documentos de texto** (Shift)
DOCX, DOC, ODT, RTF, TXT, PDF e Markdown (.md), convertendo entre si (PDF só como destino — ver limitações abaixo). Usa o LibreOffice instalado na máquina como motor, já que não existe biblioteca Rust que preserve formatação sem depender de um programa externo; sem o LibreOffice instalado, essa conversão falha com um aviso claro em vez de travar ou gerar um arquivo quebrado. Duas limitações verificadas na prática: PDF como *origem* não é oferecido (a importação corrompe acentuação e duplica conteúdo nesta versão do LibreOffice), e Markdown só converte de/para TXT (o filtro de formatação do LibreOffice para `.md` não funciona de forma confiável).

O LibreOffice roda isolado do perfil do usuário: o app usa uma cópia do perfil em uma pasta temporária, sem atualizações pendentes e com a atualização online desligada. Isso evita que uma atualização do LibreOffice já baixada abra o atualizador (janela de "carregando" + pedido de administrador) no lugar da conversão, e que a conversão dispute o perfil com um LibreOffice aberto pelo usuário. A cópia é refeita se for apagada durante a sessão, as conversões são feitas uma de cada vez e cada uma tem tempo limite de 120 s.

**Compactação ZIP** (Ctrl)
Compacta um ou vários arquivos selecionados — de qualquer tipo — em um único `.zip`, nomeado com a data e hora da compactação (`Compactado_2026-11-05_14-56-38.zip`). Implementado de forma 100% nativa, sem depender de 7-Zip, WinRAR ou qualquer outro programa instalado na máquina.

**Feedback sonoro**
Sons curtos, suaves e de volume contido, gerados pelo próprio app (Web Audio API, sem arquivos de áudio):
- ao passar o arquivo por uma opção da roda, um toque leve de "gota";
- ao escolher um formato ou o ZIP (soltando na roda ou clicando na janela principal), um "pop" ascendente;
- quando o arquivo novo fica pronto, um sino curto de três notas;
- em caso de erro, duas notas graves e abafadas, sem tom de alarme.

**Em segundo plano, de forma previsível**
- Roda na bandeja do sistema; fechar a janela principal não encerra o app.
- Abre sozinho com o Windows (ligado por padrão, com opção de desligar pelo menu da bandeja).
- Só uma instância por vez — tentar abrir de novo só traz a janela existente para frente.

**Privacidade por padrão**
Nenhum arquivo, nome de arquivo ou metadado sai da máquina em nenhuma etapa. Toda a conversão e compactação acontece em processo local.

## Possíveis usos no TRE-RN

Alguns cenários onde esse tipo de ferramenta pode ajudar no dia a dia de um órgão público:

- **Digitalização e protocolo**: converter imagens escaneadas (JPG/PNG) para PDF antes de anexar a processos (ex: SEI), sem depender de scanner com saída direta em PDF.
- **Documentos legados**: converter um `.doc` antigo para `.docx`, ou qualquer documento de texto para PDF antes de protocolar, sem precisar abrir o Word/LibreOffice manualmente.
- **Anexos com limite de tamanho**: muitos sistemas de protocolo eletrônico têm limite por arquivo — compactar vários documentos em um único `.zip` antes de anexar reduz o tamanho total e evita retrabalho.
- **Interoperabilidade de planilhas**: converter exportações de sistemas legados (CSV) para XLSX para análise em Excel, ou o caminho inverso para importação em outros sistemas.
- **Publicação institucional**: converter imagens para os formatos usados em sites, intranet ou materiais de comunicação.
- **Organização de lotes de arquivos**: compactar fotos, documentos digitalizados ou exportações de um processo inteiro em um único arquivo antes de arquivar ou enviar por e-mail.

São sugestões de uso geral — o app não foi desenhado para nenhum processo específico do tribunal, mas os módulos cobrem necessidades comuns de qualquer rotina administrativa.

## Segurança

O projeto passou por uma revisão de segurança dedicada, com foco em dependências e nos pontos onde arquivos de origem externa (fora do controle do usuário) são processados:

- **Dependências**: auditoria via `cargo-audit` contra o banco RUSTSEC encontrou 12 vulnerabilidades conhecidas (a mais grave, um estouro de memória no parser de `.xls` da biblioteca de leitura de planilhas). Todas corrigidas via atualização de dependências, exceto uma — não explorável no uso que o app faz dela (biblioteca de PDF usada só para escrever, nunca para ler um PDF fornecido pelo usuário).
- **Injeção de fórmula em CSV**: células de planilhas de origem que começam com `=`, `+`, `-` ou `@` são neutralizadas ao exportar para CSV, evitando que uma planilha de fonte externa execute uma fórmula ao ser reaberta no Excel.
- **Política de segurança de conteúdo (CSP)**: restrita ao conteúdo local do app (estava desabilitada por padrão no scaffold inicial).
- **Permissões mínimas**: o app só solicita as permissões do Tauri que realmente usa.
- **Limites de decodificação de imagem**: dimensão e alocação máximas definidas explicitamente, para que um arquivo de imagem malformado não consiga esgotar a memória do processo.

## Instalação

Baixe e rode o instalador mais recente (gerado via `npm run tauri build`, disponível em `app/src-tauri/target/release/bundle/nsis/` após o build). Como o app não é assinado digitalmente, o Windows SmartScreen pode avisar na primeira execução — clique em "Mais informações" → "Executar assim mesmo".

O instalador coloca o app em `%LOCALAPPDATA%\arquivoX\`. Ao atualizar, feche o arquivoX pela bandeja antes de rodar o instalador novo e confira se a data do `app.exe` instalado mudou: um atalho apontando para uma instalação antiga continua abrindo a versão antiga, sem as correções mais recentes.

**Recomendação para a distribuição no TRE-RN**: instalar o LibreOffice com a atualização automática desativada. O arquivoX já se protege do atualizador, inclusive para quem nunca abriu o LibreOffice, mas o LibreOffice usado fora do app continuaria tentando instalar atualizações sem permissão de administrador.

Para a instalação em massa (MSI silencioso, assinatura, LibreOffice e checklist do piloto), veja [`docs/IMPLANTACAO-TI.md`](docs/IMPLANTACAO-TI.md).

## Rodando em desenvolvimento

```bash
cd app
npm install
npm run tauri dev
```

Requer Rust (toolchain MSVC) e Node.js instalados.

Se o `npm run tauri dev` não abrir a versão de desenvolvimento:
- **Porta 1420 ocupada** (`Port 1420 is already in use`): um servidor Vite de uma sessão anterior ficou aberto. Encontre-o com `netstat -ano | findstr :1420` e encerre o processo.
- **arquivoX instalado aberto**: o app permite uma instância só, então a versão de desenvolvimento apenas traz o app instalado para frente e fecha. Saia do app instalado pela bandeja antes de rodar o modo dev.

Para rodar os testes do backend (os de documentos usam o LibreOffice instalado, se houver):

```bash
cd app/src-tauri
cargo test
```

## Stack técnica

- **Backend**: Rust + [Tauri 2](https://tauri.app/)
  - Conversão de imagem: `image`, `resvg` (SVG), `printpdf` (PDF)
  - Conversão de planilha: `calamine` (leitura), `rust_xlsxwriter` (escrita XLSX), `csv`
  - Conversão de documentos: LibreOffice instalado na máquina, chamado via `std::process::Command` em modo headless (única dependência externa opcional do projeto — as demais conversões são 100% nativas)
  - Compactação: `zip`, com nomes de arquivo gerados via `chrono`
  - Observador de teclado/mouse nativo do Windows (`windows-rs`, consulta direta de estado em vez de hooks de evento) para o gesto global de arrastar-e-soltar em qualquer lugar do sistema
  - `tauri-plugin-single-instance`, `tauri-plugin-autostart`, `tauri-plugin-dialog`
- **Frontend**: React + TypeScript + Tailwind CSS, com a roda radial desenhada em SVG (`d3-shape`) e os sons sintetizados com a Web Audio API (`app/src/sounds.ts`)

## Outros materiais do repositório

- `apresentacao-arquivoX.pdf`: apresentação de lançamento para o TRE-RN (gerador em `docs/apresentacao/`).
- `GOVERNANCA-IA-CNJ.md`: análise do arquivoX diante da Resolução CNJ nº 615/2025 (governança de IA no Judiciário).
- `docs/IMPLANTACAO-TI.md`: guia de implantação nas estações, para a equipe de TI.
- `video-campanha/`: vídeo de campanha do arquivoX (`saida/arquivoX-campanha.mp4`) e seu gerador.
- `funcionamento.mp4` e `imagens/`: demonstração e capturas da interface.
- `exemplos/`: arquivos de exemplo de cada formato suportado, para testar as conversões.

## Status

Projeto em desenvolvimento ativo. Módulos já implementados:

- [x] Conversão de imagens
- [x] Conversão de planilhas
- [x] Conversão de documentos de texto (requer LibreOffice instalado)
- [x] Compactação ZIP (um ou vários arquivos)
- [x] Roda radial (interface de seleção por gesto)
- [x] Gesto global (Shift/Ctrl + arrastar, em qualquer lugar do Windows)
- [x] Execução em segundo plano, inicialização automática, instância única
- [x] Empacotamento como instalador
- [x] Revisão de segurança
- [x] Feedback sonoro
- [x] Conversão de documentos isolada do atualizador do LibreOffice
- [ ] Novos módulos (vídeo/áudio)
