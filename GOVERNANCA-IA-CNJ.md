# arquivoX e a Governança de IA no Poder Judiciário (CNJ)

*Documento de apoio ao lançamento do arquivoX no TRE-RN. Atualizado em 02/12/2026.*

## Resumo

O arquivoX **não é um sistema de inteligência artificial**: ele converte e compacta arquivos com algoritmos determinísticos, 100% no computador do servidor, sem internet. Por isso, as obrigações da Resolução CNJ nº 615/2025 que valem especificamente para soluções de IA não incidem sobre ele, como cadastro no Sinapses, avaliação de impacto algorítmico e auditoria de modelos.

Ainda assim, o app ajuda o tribunal a cumprir a política de governança de IA do CNJ. A Resolução 615/2025 quer impedir, sobretudo, que documentos sigilosos ou com dados pessoais saiam do ambiente do Judiciário para ferramentas externas, como chatbots de IA generativa e serviços online que processam o conteúdo em servidores de terceiros. Hoje, quando um servidor precisa transformar um PDF em Word, uma planilha em CSV ou uma imagem WEBP em JPG, o caminho mais curto costuma ser um site de conversão ou um chatbot. O arquivoX faz essa tarefa sem que o arquivo saia da máquina, e assim fecha uma das portas de vazamento que a norma tenta controlar.

## 1. Normas consideradas

| Norma | Objeto | Situação |
|---|---|---|
| **Resolução CNJ nº 615, de 11/03/2025** | Diretrizes para o desenvolvimento, a utilização e a governança de soluções de IA no Poder Judiciário, incluindo LLMs e IA generativa | Vigente; art. 15 alterado pela Resolução CNJ nº 674/2026 |
| Resolução CNJ nº 332/2020 | Ética, transparência e governança da IA no Judiciário | **Revogada** pelo art. 46 da Res. 615/2025 |
| Resolução CNJ nº 674, de 25/03/2026 | Altera o art. 15 da Res. 615/2025 (composição do Comitê Nacional de IA do Judiciário) | Vigente |
| Portaria CNJ nº 270/2025, Portaria nº 30/2026 e Portaria nº 166/2026 | Composição e Regimento Interno do Comitê Nacional de IA do Judiciário (CNIAJ) | Vigentes |
| Resolução CNJ nº 363/2021 | Medidas de adequação dos tribunais à LGPD (Lei nº 13.709/2018) | Vigente |
| Resolução CNJ nº 396/2021 | Estratégia Nacional de Segurança da Informação e Cibernética do Poder Judiciário (ENSEC-PJ) | Vigente |
| Resolução CNJ nº 370/2021 | Estratégia Nacional de TIC do Poder Judiciário (ENTIC-JUD), ciclo 2021–2026 | Vigente |

A análise abaixo se concentra na Resolução 615/2025, que é a norma central de governança de IA. Os dispositivos citados foram conferidos no texto compilado publicado pelo CNJ.

## 2. Por que o arquivoX não é um "sistema de IA" para a norma

O art. 4º, I, da Res. 615/2025 define sistema de IA como aquele que, "com diferentes níveis de autonomia", processa dados "com o objetivo de gerar resultados prováveis e coerentes de decisão, recomendação ou conteúdo".

O arquivoX não gera resultados *prováveis*. A mesma entrada produz sempre a mesma saída, porque cada conversão segue regras fixas de formato: decodificar uma imagem e codificá-la em outro padrão, ler células de uma planilha e gravá-las em CSV, empacotar arquivos em ZIP. O app não tem modelo treinado, não decide, não recomenda e não cria conteúdo. É um utilitário de escritório, como um compactador ou um leitor de PDF.

Na prática, o arquivoX não precisa passar pelo ciclo de governança de soluções de IA (classificação de risco, Sinapses, avaliação de impacto). Isso não o deixa fora da política, porque os princípios de proteção de dados e segurança da informação da norma valem para qualquer tratamento de documentos do Judiciário.

## 3. Alinhamento com os fundamentos e princípios positivados

### 3.1 Proteção de dados e segredo de justiça

**O que a norma diz**
- Art. 2º, VIII: fundamento de "proteção de dados pessoais" e "respeito ao segredo de justiça".
- Art. 19, § 3º, IV: **é vedado** usar LLMs e IA generativa "de natureza privada ou externos ao Judiciário" para processar documentos ou dados sigilosos ou protegidos por segredo de justiça, salvo anonimização na origem ou mecanismos que garantam sua proteção.
- Art. 19, § 3º, III, e art. 20, II: vedação ao uso dos dados fornecidos por usuários do Judiciário para treinar modelos de terceiros.
- Art. 20, parágrafo único: vedação ao uso de dados sigilosos para treinamento, salvo anonimização prévia.

**Como o arquivoX se alinha**
- Toda conversão e toda compactação rodam localmente. Nenhum byte do arquivo é enviado à internet.
- O app não tem nenhuma biblioteca de rede entre as dependências, e a política de segurança de conteúdo (CSP) só permite comunicação interna com o próprio app.
- Como nada sai da máquina, não há fornecedor externo que possa reter, reutilizar ou usar os documentos para treinar modelos. O risco que os arts. 19 e 20 tentam controlar por contrato e regulamento simplesmente não existe aqui.
- O app oferece uma alternativa institucional a sites de conversão e chatbots, que é o tipo de uso que o art. 19, § 3º, IV, restringe.

### 3.2 Privacidade desde a concepção e por padrão

**O que a norma diz**
- Art. 4º, XIV e XV: define *privacy by design* (privacidade "desde a concepção") e *privacy by default* ("alto nível de confidencialidade de dados" por padrão).
- Art. 20, IX: exige esses mecanismos das soluções contratadas, inclusive a "possibilidade de não-armazenamento ou eliminação do histórico".

**Como o arquivoX se alinha**
- O processamento local é parte da arquitetura do app, não uma configuração que o usuário possa desligar. Nenhuma opção habilita envio a servidores.
- O app não mantém histórico, não guarda cópias dos arquivos convertidos nem coleta telemetria. O arquivo resultante é gravado ao lado do original, e mais nada fica registrado.

### 3.3 Segurança da informação e cibernética

**O que a norma diz**
- Art. 2º, VII e XI: soluções seguras, com mitigação de riscos, e "segurança da informação e cibernética".
- Art. 3º, III: "segurança jurídica e segurança da informação".
- Art. 28, § 1º: os dados do tribunal não devem ser "acessados, manipulados ou utilizados por terceiros sem autorização".
- Em linha com a ENSEC-PJ (Res. CNJ nº 396/2021).

**Como o arquivoX se alinha** (conforme a revisão de segurança registrada no README)
- **Superfície de ataque reduzida**: sem rede e com permissões mínimas do framework (Tauri). O app só solicita o que usa.
- **Injeção de fórmula em CSV neutralizada**: células iniciadas por `=`, `+`, `-` ou `@` são tratadas ao exportar, para que uma planilha recebida de fonte externa não execute fórmulas ao ser reaberta no Excel.
- **Limites de decodificação de imagem**: dimensão e memória máximas explícitas, para que um arquivo malformado não esgote os recursos da máquina.
- **CSP restrita** ao conteúdo local do app.
- **Isolamento do LibreOffice**: a conversão de documentos usa um perfil isolado e desativa o atualizador automático do LibreOffice durante a conversão.

### 3.4 Supervisão humana, transparência e previsibilidade

**O que a norma diz**
- Art. 2º, V, e art. 3º, VII: supervisão humana "em todas as etapas", "efetiva, periódica e adequada".
- Art. 3º, II: transparência, explicabilidade, contestabilidade, auditabilidade e confiabilidade.
- Art. 10, I: veda soluções que não permitam "a revisão humana dos resultados" ou que gerem "dependência absoluta" do usuário.

**Como o arquivoX se alinha**
- Nada acontece sem um gesto deliberado do servidor: arrastar o arquivo, segurar a tecla e escolher o formato. O app não age sozinho.
- O resultado é previsível e verificável. O arquivo original permanece intacto, e o servidor confere o arquivo novo antes de usá-lo.
- Não há caixa-preta. O comportamento é determinístico, e as limitações conhecidas estão documentadas, como PDF não ser oferecido como origem e Markdown só converter de/para TXT. Quando uma conversão não é possível, o app avisa claramente em vez de gerar um arquivo quebrado.

### 3.5 Inovação, eficiência e soluções locais

**O que a norma diz**
- Art. 1º, caput: "promover a inovação tecnológica e a eficiência dos serviços judiciários de modo seguro, transparente, isonômico e ético".
- Art. 1º, § 1º: respeito à autonomia dos tribunais, "permitindo o desenvolvimento e a implementação de soluções inovadoras locais".
- Art. 2º, III: "estímulo à inovação no setor público" e "incremento da eficiência dos serviços judiciários".
- Art. 3º, IV: eficiência e qualidade na prestação jurisdicional.

**Como o arquivoX se alinha**
- É uma solução desenvolvida dentro do TRE-RN para um problema real do dia a dia: converter e compactar arquivos para anexar em processos, e-mails e sistemas.
- O gesto de arrastar e soltar elimina etapas, como abrir um site, enviar o arquivo, esperar e baixar o resultado, e faz em segundos o que antes levava minutos.

### 3.6 Não dependência tecnológica, interoperabilidade e custo

**O que a norma diz**
- Art. 38, I e VI: ferramentas que facilitem a "interoperabilidade" e garantam a "não-dependência tecnológica".
- Art. 1º, § 4º, e art. 12, IV: priorizar soluções interoperáveis e compartilháveis entre órgãos judiciais.
- Art. 9º, caput, e art. 20, X: atenção à "sustentabilidade financeira" e aos custos em todo o ciclo de vida.

**Como o arquivoX se alinha**
- Conversões de imagem, planilha e ZIP são 100% nativas, sem depender de 7-Zip, WinRAR, serviços online ou assinaturas.
- A única dependência externa, opcional, é o LibreOffice, software livre já presente em muitas estações, usado apenas para documentos de texto.
- O app trabalha com formatos abertos e padronizados (PDF, ODT, ODS, CSV, PNG, ZIP), o que favorece a interoperabilidade entre sistemas e órgãos.
- Não há custo de licença nem de assinatura, e o instalador pode ser compartilhado com outros tribunais.

## 4. Se o arquivoX ganhar recursos de IA no futuro

O Anexo da Res. 615/2025 já indica onde um recurso desse tipo se encaixaria. O item **BR5** classifica como **baixo risco** o "aprimoramento ou formatação de uma atividade humana anteriormente realizada, desde que não se altere materialmente o seu resultado". O item **BR8** inclui a "anonimização de documentos". Um eventual módulo de IA (por exemplo, OCR ou anonimização automática) precisaria:

1. ser cadastrado no Sinapses antes do uso e passar pela avaliação de baixo risco no início da produção (art. 9º, § 1º);
2. ser monitorado e revisado periodicamente (art. 11, § 3º);
3. manter o processamento local, para continuar fora das vedações do art. 19, § 3º, IV.

## 5. Limites desta análise

- Este documento é uma leitura técnica de alinhamento, não um parecer jurídico. Convém submetê-lo à área de TI/segurança da informação e, se for o caso, ao comitê de governança do tribunal.
- O TRE-RN também está sujeito a normas do TSE sobre TIC, segurança e proteção de dados, que não foram analisadas aqui.
- O instalador ainda não é assinado digitalmente, e o Windows SmartScreen pode alertar na primeira execução. Assinar o instalador com certificado institucional reforçaria a confiança e a rastreabilidade da distribuição.

## Fontes

- Resolução CNJ nº 615/2025: <https://atos.cnj.jus.br/atos/detalhar/6001> (texto original: <https://atos.cnj.jus.br/files/original1555302025031467d4517244566.pdf>)
- Resolução CNJ nº 674/2026: <https://atos.cnj.jus.br/atos/detalhar/6836>
- Resoluções CNJ nº 363/2021, 370/2021 e 396/2021, na lista de atos normativos de TIC do CNJ: <https://www.cnj.jus.br/tecnologia-da-informacao-e-comunicacao/atos-normativos-de-tic/> (textos em <https://atos.cnj.jus.br>)
