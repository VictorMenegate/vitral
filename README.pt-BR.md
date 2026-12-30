# Vitral: uma ADE de código aberto para agentes de IA que programam

> English: [README.md](README.md) · Español: [README.es.md](README.es.md) · Manual: [Português](LEIA-ME.md), [English](docs/MANUAL.en.md)

**O Vitral é uma ADE, um Ambiente de Desenvolvimento Agêntico** (Agentic Development Environment).
É um app de desktop feito em volta dos agentes de IA que programam, e não em volta de um editor de
texto: os agentes escrevem o código, e você dirige, revisa e aprova. Rode vários agentes ao mesmo
tempo, lado a lado, cada um trabalhando direto numa pasta do seu computador. Veja cada comando e
cada edição que eles fazem. Deixe uma conversa seguir sozinha até acabar, ou dividir o trabalho com
outras. Monte um time de bots que passam trabalho um para o outro, rode fluxos de várias etapas,
deixe os agentes usarem um navegador embutido e fale em vez de digitar.

Gratuito e de código aberto (MIT). Linux e Windows, com um
[app para Android](#as-suas-conversas-no-celular) para continuar as conversas de qualquer lugar.
Interface em português, inglês e espanhol.

**Funciona com os agentes que você já usa:** Claude Code, Codex CLI, Gemini (Antigravity CLI),
GitHub Copilot CLI, Cursor Agent, OpenCode, Qwen Code, Kimi e Grok. O Vitral usa o login e o plano
de cada agente, então **não há chave de API para colar**.

![A janela do Vitral: a lista de conversas à esquerda, com o que espera você em cima, e uma conversa aberta com o plano, um bloco de código e a caixa de mensagem](docs/imagens/conversa.png)

## Por que uma ADE

Uma IDE é feita para uma pessoa que escreve código. Uma ADE é feita para agentes que escrevem
código enquanto você acompanha. A unidade de trabalho deixa de ser o arquivo e passa a ser a
conversa com um agente, e o que você precisa muda junto: um lugar para todas as sessões dos
agentes, o que espera você em cima, permissões que dá para ler antes de permitir, revisar e
desfazer o que mudou, limites do plano que não param o trabalho, e agentes que trabalham juntos. É
isso que o Vitral é.

## O que ele faz

### Vários agentes em paralelo

- **Uma lista com todas as conversas.** O que precisa de você (uma permissão, um plano, uma parada, um
  erro, uma resposta nova) e o que está rodando ficam em cima, depois os fixados, depois o resto.
  Ctrl+K busca nos títulos, nas mensagens e nas pastas.
- **Cada conversa mexe direto numa pasta.** O agente roda na sua pasta, como no terminal: sem cópia
  e sem etapa de juntar. **Conversa em outra pasta…** oferece as pastas que já têm conversa,
  qualquer pasta do computador ou **Sem pasta**, só para conversar.
- **Lado a lado.** Até 4 conversas em painéis, cada painel com abas. Arraste uma conversa para o
  meio de um painel para virar aba, ou para a borda para abrir ao lado.
- **Troque de agente no meio da conversa.** Escolha o modelo de outro agente e a conversa passa
  para ele com o que já foi dito. Um segundo agente pode revisar cada edição sozinho.
- **Traga o seu histórico.** As sessões do Claude Code do terminal e da extensão do VS Code viram
  conversas, com o histórico, na pasta delas.

### Ver e controlar o que os agentes fazem

- **A trilha inteira de cada resposta.** O trabalho dobra numa linha ("Trabalhou 6 min · 13 comandos
  · editou carrinho.py") que abre cada comando, edição e subagente, com tokens e tempo.
- **Permissões à vista.** Cada pedido vira um cartão com o comando inteiro. O que tem parte
  arriscada (`rm -rf`, `sudo`, `| sh`) pede para segurar o botão antes de permitir.
- **Revisar e desfazer.** O painel **Detalhes** mostra o que a conversa editou e, em **Na pasta**,
  tudo o que o git vê mudado, com o diff e um **Desfazer** por arquivo. **Voltar os arquivos**, numa
  mensagem sua, põe de volta o que o agente mudou desde ela.
- **Imagens na resposta.** Peça para ver uma imagem e o agente a mostra na conversa, do seu computador
  ou da internet; um clique a abre grande. A da internet espera o seu **Mostrar**, a menos que você já
  tenha liberado o site.
- **O limite do plano não para o trabalho.** No limite de uma conta, a conversa segue em
  outra conta, ou repete o pedido sozinha quando o limite renova.

### Trabalho que vai até o fim

Nada disto começa sozinho: você liga no "…" da caixa, ou pede na mensagem.

- **Até terminar.** A conversa mantém uma lista do que falta e segue sozinha até fechar tudo, mesmo
  com a aba fechada, depois de o plano renovar ou de o Vitral reabrir. Quando para, diz por quê.
- **Pronto com prova.** Cada item fecha com uma prova: o Vitral confere se o comando rodou e passou,
  ou se o arquivo existe, e outro agente confere a lista toda antes do fim. O que faltou volta para
  quem fez.
- **Frentes.** Peça para dividir, e a conversa abre outras, cada uma com o pedido dela e o que conta
  como pronto. Trabalham duas por vez (você escolhe de 1 a 4), nunca duas escrevendo na mesma pasta,
  e o resultado volta numa mensagem só.
- **Memória entre conversas.** Os agentes procuram no que já foi conversado quando precisam, e o
  Codex, o Gemini e os outros também sabem onde está a memória do projeto. Quando ela enche ou fica
  com notas soltas, **Arrumar** propõe o que juntar e tirar, com uma cópia guardada antes.

### Bots, canais e fluxos

- **Bots.** Cada bot tem nome, instruções, a IA, uma pasta, uma memória própria e um rosto que
  mostra se ele está trabalhando, esperando você ou travado. Um bot pede ajuda a outro e espera a
  resposta, ou cria bots e fluxos novos quando você pede.
- **IAs reserva.** Quando o plano de um bot bate o limite, ele passa para a próxima IA da lista e
  volta sozinho quando o plano renova.
- **Canais.** Uma conversa com vários bots: `@nome` fala com um; sem citar ninguém, o líder do canal
  responde ou passa o trabalho a um colega.
- **Fluxos.** Etapas em sequência, cada uma de um bot, com a sua aprovação antes de uma etapa,
  etapas que rodam juntas, condições, campos que a resposta tem de trazer, hora marcada ou
  intervalo, e um gatilho pela linha de comando: `vitral --fluxo "Relatório" "pedido 42"`. A
  passada que falhou continua da etapa em que parou, e o histórico guarda as últimas.

![Um canal com três bots, cada um com o seu rosto: você pergunta o que falta para um lançamento, o bot líder passa o trabalho para o redator e o revisor, e as respostas deles voltam para o canal](docs/imagens/bots-canal.png)

![Um fluxo desenhado como um quadro: o gatilho marcado para as segundas às 8 h e, embaixo, duas etapas que rodam juntas, lado a lado, cada uma com o bot, o pedido, uma condição, os campos que a resposta tem de trazer e a última resposta](docs/imagens/fluxo.png)

![A criação de um bot: o rosto grande com a cor para escolher, o nome, o papel, o que ele faz, a IA e os modelos prontos embaixo](docs/imagens/bot-novo.png)

![As configurações de um bot: o rosto e a cor, o nome, o papel e as instruções, e o grupo Cérebro com a IA e a IA reserva](docs/imagens/ia-do-bot.png)

### Um navegador para os agentes

Os agentes abrem páginas, leem, clicam e preenchem formulários num navegador dentro do Vitral. O
painel da direita mostra em miniatura as páginas que eles abriram, com o que cada agente faz na
dele; um clique numa e o navegador ocupa a janela inteira, com a página em tamanho real, as abas dos
agentes em cima e uma caixa para falar com o agente embaixo. O navegador é do agente: você clica e
escreve na mesma página, e o endereço que você abre na aba dele ele vê e usa. A conversa avisa
quando o agente dela abriu uma página, com a miniatura e o que ele está fazendo nela. Cada site pede
a sua permissão, os endereços da rede do próprio aparelho nunca abrem, e o que a página diz chega ao
agente marcado como texto de terceiros. Quando só você pode seguir (uma senha, um código, um
CAPTCHA), o agente pede, o navegador vem para a frente, e o que você digita nunca passa pelo modelo.
Precisa de um navegador da família Chromium instalado (Chrome, Chromium, Edge, Brave ou Helium); no
Linux, o Vitral fala com ele por um cano privado, sem porta aberta.

![A conversa de um bot à esquerda e, no painel da direita, a página que ele abriu em miniatura: o pagamento de uma loja onde ele aplicou um cupom](docs/imagens/navegador.png)

### As suas conversas no celular

O app para Android mostra as conversas do seu computador e as continua de qualquer lugar, com o
computador ligado. Leia a resposta e o trabalho por trás dela, responda com foto ou arquivo, permita
ou negue um pedido, aprove um plano, pare, ou comece uma conversa numa das suas pastas. Ele avisa
quando uma conversa termina ou precisa de você, com **Permitir** e **Negar** no próprio aviso.

Ligue em **Configurações › Celular** e leia o código. Não há conta nem servidor nosso: o celular e o
computador falam direto quando as redes deixam, e por um relay público do
[iroh](https://github.com/n0-computer/iroh) quando não deixam. O que passa entre os dois vai cifrado
de ponta a ponta; o relay vê só os endereços IP, os horários e o volume. Com ele ligado, fechar a
janela não encerra o Vitral, e o celular continua achando o computador.

![O app para Android: a lista de conversas com o que está rodando e o que espera você, uma conversa aberta com o trabalho dobrado numa linha, e um pedido de permissão com Permitir e Negar](docs/imagens/celular.png)

### Voz

Clique no microfone e fale: o texto vai aparecendo na caixa enquanto você fala, transcrito no seu
próprio computador, então o áudio não sai dele. O modelo de voz (670 MB) é baixado na primeira vez.

### Configurações com busca

O **Ctrl+,** abre as configurações, e é só escrever: a opção aparece ali mesmo, de qualquer uma das
quatorze partes, pronta para mudar. Os atalhos, o som e o horário de silêncio, a largura da conversa, as
teclas de enviar e de parar, o editor e o terminal que abrem os seus arquivos. **Restaurar** devolve uma
parte inteira ao padrão, com **Desfazer**, e as suas opções podem ser copiadas para outro computador.

![As configurações: o campo de busca e as quatorze partes à esquerda e, à direita, as opções da conversa, da largura do texto à tecla que envia a mensagem](docs/imagens/configuracoes.png)

### E mais

- **Nada se perde numa queda.** Se o Vitral fechar ou o computador desligar, o que estava rodando
  fica parado com **Retomar**. Com um agente trabalhando, o computador não suspende.
- **Próxima mensagem sugerida.** Depois de cada resposta, a caixa sugere o que mandar; o Tab aceita.
- **Quadro de ideias** (Ctrl+I) para o que fazer depois.
- **Memória da equipe.** Ligue um servidor de memória compartilhada e os agentes dividem o que
  aprendem; você busca e lê dentro do Vitral.

### Uma conversa nova em qualquer pasta

![A paleta de conversa nova: as pastas que já têm conversa, com o caminho embaixo do nome, outra pasta e sem pasta](docs/imagens/novo-chat-em-outra-pasta.png)

### Achar o que foi dito

O Ctrl+F busca dentro da conversa, com o contador, o F3 para andar entre os achados e os achados
destacados, sem ligar para acento e caixa.

![A busca dentro da conversa: o campo com o termo, o contador de achados e os achados destacados ao longo da conversa](docs/imagens/busca-na-conversa.png)

## Instalar

### O que você precisa ter antes

- **Pelo menos um agente** instalado e com login feito (qualquer um dos de cima). O Vitral oferece
  instalar o Codex e o Gemini para você.
- **Git.**
- Um **plano** que aguente vários agentes ao mesmo tempo. O Vitral mostra o uso de cada plano.
- O que faltar aparece como aviso na janela.

### Linux (x86_64)

```sh
curl -fsSL https://github.com/VictorMenegate/vitral/releases/latest/download/instalar.sh | sh
```

Sem `sudo` e sem compilar. O script confere o `SHA256SUMS` (e a assinatura, se o `minisign`
estiver instalado), baixa o pacote, testa se o binário abre e instala só na sua pasta pessoal:

- o app em `~/.local/share/vitral/app/<versão>/`, com os links `atual` e `anterior`;
- o atalho, os ícones e o comando `vitral` em `~/.local/bin` (se a pasta existir);
- os dados em `~/.local/share/vitral` e as preferências em `~/.config/vitral`.

Precisa da glibc 2.39 ou mais nova (Ubuntu 24.04, Fedora 40 e seguintes).

**As atualizações são automáticas.** O Vitral procura a versão nova, confere a assinatura, instala
em segundo plano e avisa uma vez: "Versão X pronta · Reiniciar". Ele **nunca reinicia sozinho**, e
pergunta antes se há agentes trabalhando. Em **Configurações › Atualizações** você escolhe
Automáticas, Só avisar ou Desligadas. Se a versão nova não abrir duas vezes, a próxima tentativa
volta para a anterior e avisa.

### Windows 10 (1809) e 11, x64

Baixe o `vitral-<versão>-windows-x86_64-instalador.exe` do
[release mais recente](https://github.com/VictorMenegate/vitral/releases/latest) e rode. A
instalação é por usuário, **sem administrador**.

- **O SmartScreen avisa na primeira vez.** O instalador não tem certificado pago de assinatura,
  então o Windows mostra o SmartScreen: **Mais informações › Executar assim mesmo**. A conferência
  de verdade é o SHA-256 e a assinatura minisign, abaixo.
- O app vai para `%LOCALAPPDATA%\Programs\Vitral`, com atalho no menu Iniciar; os dados em
  `%LOCALAPPDATA%\vitral` e a configuração em `%APPDATA%\vitral`. Desinstalar tira só o programa:
  os dados e a configuração ficam.
- Precisa também do **Git for Windows**: o Claude Code roda os comandos dele no Git Bash.
- Há também o `.zip` **portátil**: rode o `vitral.exe` direto. Ele só avisa das versões novas, com
  **Baixar**, que abre a página do release.

### Android 8 ou mais novo

No celular, abra o
[`vitral-android.apk`](https://github.com/VictorMenegate/vitral/releases/latest/download/vitral-android.apk)
e instale. O Android pede uma vez para liberar a instalação pelo navegador. Depois, no computador,
abra **Configurações › Celular**, ligue, e leia o código de **Mostrar código** com o app.

- O celular e o computador devem ter a mesma versão. Quando o do computador é mais novo, o app
  oferece o APK certo.
- Quem conecta pode fazer o que você faz no app. Perdeu o celular? **Remover**, no mesmo lugar.

## Conferir o que você baixou

Todo arquivo do release está no `SHA256SUMS`, assinado com **minisign** (Ed25519). A chave pública
é a [`pacote/vitral.pub`](pacote/vitral.pub), a mesma que vai dentro do app para conferir toda
atualização automática.

```sh
# na pasta onde você baixou os arquivos do release
minisign -Vm SHA256SUMS -P RWTYL8CpwbDBQDlQSSec/5qzypGrJ8CnO/aKN6XDMIuKEQajo8ZmyHoS
sha256sum -c SHA256SUMS --ignore-missing
```

O `vitral-versao.json` (o manifesto que o atualizador lê) tem a assinatura dele,
`vitral-versao.json.minisig`.

## Como funciona

```
você
 │
 ├─ conversa "Cupom no carrinho" ─── direto em ~/Projetos/loja
 ├─ conversa "Rodapé novo"       ─── direto em ~/Projetos/site
 ├─ bot      "Revisor"           ─── em ~/Projetos/loja, chamado pelas conversas
 └─ ...
```

- **Uma conversa, uma pasta.** Cada conversa roda o agente dela direto na pasta: o que ele muda já
  está na sua pasta. Permissão, modelo, esforço e conta são escolhidos por conversa.
- **Conversas que se falam.** O agente de uma conversa manda mensagem a outra, abre uma nova ou pede
  a um bot. Depois de 6 mensagens automáticas seguidas entre as mesmas duas, o Vitral espera você.
- **Os seus dados ficam com você.** As conversas ficam no seu computador, gravadas de um jeito que
  aguenta queda de energia. O agente chama o modelo dele com o login dele; a voz é transcrita na
  máquina.

## Perguntas

**Existe um app de desktop para o Claude Code, o Codex e os outros agentes que programam?**
Sim: o Vitral roda todos numa janela, vários ao mesmo tempo, com o login de cada um.

**Dá para rodar vários agentes de IA em paralelo no mesmo projeto?**
Dá. Cada conversa trabalha na pasta dela, e o Vitral avisa quando duas editam o mesmo arquivo.

**Precisa de chave de API?**
Não. Usa o login e o plano de cada agente que você já tem.

**O meu código ou a minha voz vão para algum lugar novo?**
Não. O código só vai para onde o seu agente já manda, e a voz é transcrita no seu computador. Com o
app do celular ligado, as conversas também vão para o seu celular, cifradas de ponta a ponta.

## O que o Vitral não é

- **Não é um editor.** O Vitral organiza e acompanha os agentes; quem escreve o código são eles.
- **Não é um modelo.** Ele não tem IA própria: usa os planos dos seus agentes, e vários ao mesmo
  tempo gastam mais deles.
- **Não é um servidor.** Não há serviço em segundo plano: fechar a janela deixa parado o que
  trabalhava, com **Retomar** na próxima abertura (em **Até terminar**, a conversa continua sozinha), e
  os fluxos com hora rodam com o Vitral aberto. Com o celular ligado, ou com **Seguir com a janela
  fechada** nas Configurações, ele segue sem a janela até você escolher **Encerrar**.
- **Um por usuário.** Abrir de novo passa o pedido para a janela que já está aberta.

## Para desenvolver

```sh
git clone https://github.com/VictorMenegate/vitral.git
cd vitral
cargo build                     # o rust-toolchain.toml fixa a versão do Rust
cargo test
./target/debug/vitral           # abre o app
./target/debug/vitral --versao  # versão, canal e commit, sem janela
```

No Fedora, as dependências de compilação: `libxkbcommon-devel libxkbcommon-x11-devel wayland-devel
vulkan-loader-devel fontconfig-devel freetype-devel libxcb-devel`. No Ubuntu 24.04:
`pkg-config libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev libx11-dev
libwayland-dev libvulkan-dev libfontconfig-dev libfreetype-dev`.

`CLAUDE_FALSO=1` troca o agente por um de mentira, que não chama modelo nenhum, para testar, e o
`ferramentas/aceite-do-time.sh <binário>` roda a conferência de ponta a ponta dos bots, canais,
fluxos e do navegador. O `ferramentas/prints-readme.sh <binário>` tira de novo as imagens deste
README, do app de verdade com dados de demonstração.

## Mais documentação

- **[LEIA-ME.md](LEIA-ME.md)**: o manual, com como cada parte funciona, o que foi decidido e as
  armadilhas ([em inglês](docs/MANUAL.en.md)).
- **[NOVIDADES.md](NOVIDADES.md)**: o que mudou em cada versão; as notas do release no GitHub têm o
  mesmo texto.

## Licença

O Vitral é MIT: veja a [LICENSE](LICENSE). O código e as fontes de terceiros que vão junto mantêm
as licenças deles, ao lado deles no repositório (`vendor/`, `assets/fontes/OFL.txt`).
