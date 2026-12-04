# Implantação do arquivoX nas estações do TRE-RN

*Guia para a equipe de TI. Atualizado em 04/12/2026.*

## 1. Pré-requisitos da estação

| Item | Obrigatório? | Observação |
|---|---|---|
| Windows 10/11 64 bits | Sim | |
| Microsoft Edge WebView2 Runtime | Sim | Já vem no Windows 11 e nas versões atualizadas do Windows 10. |
| LibreOffice | Só para converter documentos de texto | Precisa estar em `C:\Program Files\LibreOffice` (ou `Program Files (x86)`). Sem ele, imagens, planilhas e ZIP funcionam normalmente e, quando alguém tenta converter um documento, o app mostra uma mensagem pedindo a instalação do LibreOffice. |

## 2. Qual instalador usar

O build (`npm run tauri build` em `app/`) gera dois instaladores em `app/src-tauri/target/release/bundle/`:

- **`msi/arquivoX_<versão>_x64_en-US.msi`**: instala para a **máquina toda** (`C:\Program Files\arquivoX`). **É o indicado para distribuição em massa** (GPO de atribuição a computador, SCCM/Intune):

  ```
  msiexec /i arquivoX_0.1.0_x64_en-US.msi /qn /norestart
  ```

- **`nsis/arquivoX_<versão>_x64-setup.exe`**: instala só para o **usuário atual** (`%LOCALAPPDATA%\arquivoX`), sem precisar de administrador. Serve para instalações avulsas. Para instalar em modo silencioso: `arquivoX_0.1.0_x64-setup.exe /S`.

Não misture os dois na mesma estação. Um atalho apontando para a instalação errada continua abrindo a versão antiga.

**Atualizações:** o MSI só substitui a versão instalada se o número de versão aumentar. Antes de cada nova distribuição, suba o campo `version` em `app/src-tauri/tauri.conf.json` e em `app/src-tauri/Cargo.toml`.

Na primeira vez que roda, o app se registra para iniciar com o Windows (na chave `Run` do usuário). Ele fica na bandeja e pode ser fechado pelo menu da bandeja. O usuário pode desligar a inicialização automática pelo mesmo menu.

## 3. Assinatura digital e SmartScreen

Os instaladores **não são assinados**. Instalados por GPO/SCCM/Intune, isso normalmente não gera alerta para o usuário. Já um instalador baixado e executado manualmente aciona o SmartScreen ("O Windows protegeu o computador").

Opções, da melhor para a pior:

1. Assinar o `.msi` e o `.exe` com um certificado de *code signing* do tribunal (`signtool sign /fd sha256 /tr <servidor de carimbo de tempo> /td sha256 <arquivo>`).
2. Distribuir só por ferramenta de gerência, sem o usuário executar o instalador.
3. Orientar o usuário a clicar em "Mais informações" e depois em "Executar assim mesmo". Isso gera chamados e ensina um hábito ruim de segurança, por isso não é recomendado em escala.

## 4. LibreOffice

Recomendação: instalar o LibreOffice **sem o componente de atualização online**, para que nenhuma estação tente se atualizar sozinha:

```
msiexec /i LibreOffice_<versão>_Win_x86-64.msi /qn ALLUSERS=1 REMOVE=gm_o_Onlineupdate
```

O arquivoX já se protege do atualizador do LibreOffice. Ele roda as conversões num perfil próprio com a atualização desligada, inclusive para usuários que nunca abriram o LibreOffice. Mesmo assim, um LibreOffice com o atualizador ligado continua tentando se atualizar quando o usuário o abre diretamente.

Atualizações do LibreOffice devem ser distribuídas pela TI, como qualquer outro software.

## 5. Piloto antes do rollout geral

Antes de instalar em todas as estações, instale em um setor (5 a 10 máquinas) com o perfil padrão de servidor, **sem direitos de administrador**, e confira:

- [ ] O app inicia sozinho após o logon e aparece na bandeja.
- [ ] Imagem → PDF, planilha `.xlsx` → CSV e vários arquivos → ZIP funcionam (há arquivos de teste em `exemplos/`).
- [ ] Documento `.docx` → PDF funciona **numa conta que nunca abriu o LibreOffice**. É o caso mais delicado, e nenhum `updater.exe` pode aparecer.
- [ ] O gesto (segurar Shift ou Ctrl e arrastar o arquivo) abre a roda sobre outros programas, inclusive com o Explorer em tela cheia.
- [ ] Antivírus e EDR do tribunal não bloqueiam o app nem o `soffice.exe` chamado por ele.
- [ ] Uma atualização (MSI com versão maior) substitui a anterior sem deixar duas instalações.

## 6. Suporte

Problemas relatados por usuários devem ser registrados pelo canal de atendimento de TI do tribunal e encaminhados ao responsável pelo arquivoX. Para diagnosticar, colete:

- A versão instalada (pasta e data do `arquivoX.exe` / `app.exe`).
- O tipo de arquivo de origem e o formato de destino.
- A mensagem de erro exibida pelo app.
- Se o LibreOffice está instalado e em qual pasta.
