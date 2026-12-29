<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/streamerz-dark.svg">
    <img src="assets/brand/streamerz.svg" alt="streamerz" width="120">
  </picture>
</p>

<h1 align="center">Streamerz</h1>

<p align="center">
  Um app leve e rápido para automatizar lives, escrito em Rust.<br>
  Chat da Twitch, Kick, YouTube e TikTok, OBS Studio, Streamlabs Desktop e as ações, os gatilhos e os
  servidores do Streamer.bot, em uma janela pequena que mora na bandeja do sistema.
</p>

<p align="center">
  <a href="https://github.com/PedroZamecki/streamerz/releases/latest"><img alt="Última versão" src="https://img.shields.io/github/v/release/PedroZamecki/streamerz?label=release&color=2f6feb"></a>
  <a href="https://github.com/PedroZamecki/streamerz/actions/workflows/build.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/PedroZamecki/streamerz/build.yml?branch=main&label=build"></a>
  <a href="https://github.com/PedroZamecki/streamerz/actions/workflows/security.yml"><img alt="Verificações de segurança" src="https://img.shields.io/github/actions/workflow/status/PedroZamecki/streamerz/security.yml?branch=main&label=security"></a>
  <a href="https://github.com/PedroZamecki/streamerz/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/PedroZamecki/streamerz/total?color=2da44e"></a>
  <a href="LICENSE"><img alt="Licença MIT" src="https://img.shields.io/github/license/PedroZamecki/streamerz"></a>
  <img alt="Windows e Linux" src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-71717a">
  <img alt="Rust" src="https://img.shields.io/badge/made%20with-Rust-dea584">
  <a href="https://github.com/PedroZamecki/streamerz/commits/main"><img alt="Último commit" src="https://img.shields.io/github/last-commit/PedroZamecki/streamerz"></a>
  <a href="LOCALIZATION.pt-BR.md"><img alt="Traduções são bem-vindas" src="https://img.shields.io/badge/translations-welcome-8957e5"></a>
  <a href="CONTRIBUTING.md"><img alt="Pull requests são bem-vindos" src="https://img.shields.io/badge/PRs-welcome-2da44e"></a>
</p>

<p align="center">
  <a href="#instalar">Instalar</a> |
  <a href="#por-que-usar">Por que usar</a> |
  <a href="#overlays">Overlays</a> |
  <a href="#idiomas">Idiomas</a> |
  <a href="#como-contribuir">Como contribuir</a> |
  <a href="docs/COMMANDS.pt-BR.md">Comandos</a> |
  <a href="docs/INTEGRATIONS.pt-BR.md">Integrações</a> |
  <a href="PLUGINS.pt-BR.md">Plugins</a> |
  <a href="SECURITY.pt-BR.md">Segurança</a>
</p>

<p align="center">
  <img src="assets/screenshots/actions.png" alt="A página Ações" width="49%">
  <img src="assets/screenshots/settings.png" alt="A página Configurações" width="49%">
</p>

## Duas telas no OBS

<p align="center">
  <img src="assets/screenshots/rift-16x9.webp" alt="Jogo na horizontal com a câmera cobrindo o minimapa" width="74%">
  <img src="assets/screenshots/rift-9x16.webp" alt="Cena vertical com a câmera acima da luta e o campeão e a barra de vida abaixo" width="23.4%">
</p>

Estas cenas do OBS usam imagens de exemplo. Em **Transmissão**, clique no nome de uma cena para inspecioná-la.
Use **Adicionar** para colocar de novo uma fonte que já existe. Recorte cada cópia separadamente para manter a
barra de vida e as habilidades legíveis na vertical. O botão de reproduzir troca de cena.

## Por que usar

- **Leve.** Escondido na bandeja, com a Twitch e o OBS conectados, fica abaixo de 25 MB de RAM e não usa CPU
  parado: esconder fecha por completo o processo da interface enquanto o motor segue rodando. Nada que você não
  ligar abre um socket, um temporizador ou uma tarefa, e a **Economia agressiva de memória** em Configurações
  enxuga ainda mais as lives com muito movimento.
- **Compatível.** Os mesmos servidores WebSocket, HTTP, UDP e Stream Deck, os mesmos pedidos, eventos e textos de
  importação do Streamer.bot: overlays, ferramentas e suas ações atuais funcionam sem mudanças.
- **Só o que você usa.** **Configurações > Módulos** desliga plataformas, o OBS e serviços. O que está desligado
  não conecta a nada, não carrega nada e sai da janela, e as configurações e ações dele ficam para quando voltar.
- **Feito para quem está ao vivo.** Uma conexão perdida é refeita sozinha, e uma mensagem para o TikTok espera o
  navegador em vez de se perder. Só o que precisa de você (um login que expirou, uma senha errada) pede atenção,
  e as atualizações esperam a live terminar.
- **Tudo em um só lugar.** Chat de várias plataformas, informações da live, anúncios e clipes (**Transmissão**),
  enquetes e palpites (**Enquetes**), overlays e caixas de alerta para o OBS com prévia ao vivo (**Overlays**),
  reprodução de sons, mesa de som e texto para fala com as vozes do sistema ou vozes neurais locais opcionais
  (**Sons**), comandos, temporizadores, filas, globais, observadores de arquivos, doações (StreamElements,
  Streamlabs, DonorDrive), atalhos de teclado e cliques do mouse, e mais.
- **Extensível.** Os plugins rodam em uma sandbox WebAssembly (veja [PLUGINS.md](PLUGINS.pt-BR.md)), pacotes
  `.streamerz` juntam overlays com as ações e configurações deles, e um servidor MCP deixa um assistente de IA
  criar e testar ações para você.
- **Privado.** Os logins ficam no chaveiro do seu sistema (DPAPI no Windows), nunca em texto puro. Sites não
  alcançam seus servidores locais.
- **Nativo.** Interface de desktop em GPUI, rápida e acelerada pela GPU, temas escuro e claro que seguem o
  sistema, vários idiomas, notificações nativas e atualizações que se mantêm em dia sozinhas.

## Instalar

Baixe a [versão mais recente](https://github.com/PedroZamecki/streamerz/releases):

| Sistema | Arquivo | Atualizações |
| --- | --- | --- |
| Windows | `Streamerz-windows-x86_64.exe` | Streamerz |
| Linux, Flatpak | `Streamerz-linux-x86_64.flatpak`, ou `flatpak install --user https://pedrozamecki.github.io/streamerz/streamerz.flatpakref` | Flatpak, junto com seus outros apps |
| Debian, Ubuntu, Mint | `Streamerz-linux-x86_64.deb` | `apt`, pelo repositório que ele adiciona |
| Fedora, openSUSE | `Streamerz-linux-x86_64.rpm` | `dnf` ou `zypper`, pelo repositório que ele adiciona |
| Arch | `Streamerz-linux-x86_64.pkg.tar.zst`, ou o [repositório do pacman](https://pedrozamecki.github.io/streamerz/) | `pacman` |
| Linux (qualquer distribuição) | `Streamerz-linux-x86_64.AppImage`, ou só o programa `Streamerz-linux-x86_64` (`chmod +x` e execute) | Streamerz |

[pedrozamecki.github.io/streamerz](https://pedrozamecki.github.io/streamerz/) tem o passo a passo de cada um. O
Flatpak vê só parte do sistema: os gatilhos **Process Started** e **Process Stopped** não enxergam programas
fora dele (os outros formatos enxergam).

Ele começa escondido na bandeja: clique no ícone para abrir a janela. As configurações ficam em `streamerz.json`
(e a versão anterior em `streamerz.json.bak`). Se o carregamento falhar, o Streamerz guarda o arquivo danificado
em uma cópia `.damaged` separada antes de salvar configurações novas. **Configurações > Atualizações** define o
que fazer com versões novas: perguntar antes (o padrão), baixar em segundo plano e usar no próximo início, ou
deixar para lá. O Streamerz verifica de hora em hora enquanto está aberto e avisa com uma notificação do sistema.
O Flatpak e os pacotes são atualizados pelo sistema, então eles não verificam.

A página **Complementos** reúne tudo o que o Streamerz baixa: o módulo do OBS, a extensão de navegador e as
vozes. Ela mostra o que você tem e o que há de mais novo, o andamento de um download, e pode parar, atualizar ou
remover. O módulo e a extensão são conferidos pelas assinaturas. Os arquivos do OBS só mudam depois que você
concorda. Você pode deixar o OBS aberto e reiniciá-lo depois para carregar a atualização.

A janela é desenhada pela GPU. Quando a GPU não consegue (sem driver, placa antiga, máquina virtual, área de
trabalho remota), o Streamerz passa sozinho a desenhar no processador: WARP do Direct3D no Windows, llvmpipe ou
lavapipe do Mesa no Linux. Se a janela ainda ficar em branco ou desenhar errado, ligue a **Renderização por
software** no menu da bandeja ou em **Configurações > Aparência** (ou inicie o Streamerz com
`STREAMERZ_SOFTWARE_RENDER=1`).

## Onde ficam as coisas

Na primeira execução o Streamerz pergunta onde guardar as configurações, sugerindo a pasta que o seu sistema
espera (`%APPDATA%\\streamerz`, `~/.config/streamerz`). **Configurações > Arquivos** mostra o arquivo em uso, com
**Abrir arquivo**, **Copiar caminho** e **Abrir pasta** (ou passe `--config <path>` ao iniciar para usar outro
arquivo). Ao lado do arquivo de configurações:

- `logs/`: o registro atual (`latest.log`), os sete últimos compactados e um `crash-*.txt` para cada falha.
  O relatório diz o que o app estava fazendo (a página, os últimos cliques, seu sistema), para o problema poder
  ser reproduzido. A página **Falhas** os lista, e **Backups** cria backups automáticos nas atualizações
  (guardando os 10 últimos), além de cópias manuais das suas configurações e dos dados da Comunidade.
- Se a última execução falhou, o próximo início oferece enviar o relatório como uma issue do GitHub já
  preenchida (você lê e edita antes; logins nunca entram nela, e sua pasta pessoal fica oculta).

O histórico do chat nunca é salvo: é lido da Twitch, Kick e YouTube quando você entra, e fica na memória.

## Idiomas

O Streamerz fala os idiomas abaixo, escolhidos em **Configurações**. Cada um é um único arquivo em
`assets/locales`, feito pelas pessoas listadas aqui. O seu está faltando, ou alguma palavra está estranha?
Basta um arquivo e nenhum código: veja [LOCALIZATION.md](LOCALIZATION.pt-BR.md).

| Idioma | Código | Traduzido por | Adicionado em |
| --- | --- | --- | --- |
| English (United States) | `en_US` | <img src="https://github.com/PedroZamecki.png?size=32" width="24" alt="" align="center"> [Pedro Zamecki](https://github.com/PedroZamecki) | [#60](https://github.com/PedroZamecki/streamerz/pull/60) |
| Português (Brasil) | `pt_BR` | <img src="https://github.com/PedroZamecki.png?size=32" width="24" alt="" align="center"> [Pedro Zamecki](https://github.com/PedroZamecki) | [#64](https://github.com/PedroZamecki/streamerz/pull/64) |

*Inclua seu idioma e sua linha no mesmo pull request: o crédito é seu aqui.*

## Os servidores do Streamer.bot

O Streamerz responde no servidor WebSocket do Streamer.bot (`ws://127.0.0.1:8080/`, ligado por padrão), no
servidor HTTP (porta 7474), no servidor UDP (porta 4242) e no servidor de Stream Deck (porta 8059), todos
desligados por padrão, com os mesmos pedidos, eventos e autenticação, então ferramentas feitas para o
Streamer.bot (songrequestz, overlays e clientes) conectam sem mudanças. Ligue, desligue ou edite cada servidor
na página **Servidores** (as mudanças valem na hora), junto com clientes WebSocket e servidores WebSocket
personalizados.

<p align="center">
  <img src="assets/screenshots/servers.png" alt="A página Servidores" width="75%">
</p>

Diferente do Streamer.bot, sites não conseguem alcançá-los: uma página de navegador de outro site (que poderia
rodar suas ações ou escrever no chat como seu bot) é recusada. Apps, overlays locais (fontes de navegador do OBS
com arquivos locais, `localhost`) e os sites que você listar em **Servidores > WebSocket** entram.

## Seus logins

Logins (tokens, cookies) e senhas ou segredos que você digita nunca são gravados em texto puro no
`streamerz.json`: no Windows são criptografados para o seu usuário (DPAPI); no Linux, com uma chave guardada no
chaveiro (GNOME Keyring, KWallet, KeePassXC), que pode pedir para desbloquear na primeira vez. Sem um chaveiro
eles ficam no arquivo, que só você pode ler. **Sair da conta** também revoga o login na Twitch, Kick e Google.
Copiar o `streamerz.json` para outro computador ou usuário não leva os logins: entre de novo. Importar ações que
executam programas mostra quais são e pergunta antes.

## Spotify

O Spotify é opcional. Para conectar, você precisa do Spotify Premium e de um app de desenvolvedor do Spotify seu:

1. Crie um app no [painel de desenvolvedor do Spotify](https://developer.spotify.com/dashboard),
   selecione Web API e adicione `http://127.0.0.1:45564/callback` como redirect URI.
2. No Streamerz, abra **Integrações**, clique em **Configurar** no cartão do Spotify e informe o client ID do
   app. Se precisar, adicione sua conta do Spotify na página User Management do app.
3. Escolha **Conectar** e autorize o acesso no navegador.

Apps do Spotify em modo de desenvolvimento têm limites de conta e de usuários. Veja o [guia de cotas do Spotify](https://developer.spotify.com/documentation/web-api/concepts/quota-modes)
para os requisitos atuais. O Streamerz lê a faixa atual e coloca um link, URI ou nome de música do Spotify na
fila de reprodução pelas ferramentas WebSocket e MCP dele. O nome de uma música é buscado no Spotify e é usado o
resultado que melhor combina com as palavras (título e artista, em qualquer ordem, com ou sem hífen); citar o
artista ajuda. A reprodução do Spotify já precisa estar disponível; o Streamerz não toca áudio. O pedido para a
fila pode falhar se o Spotify não tiver um dispositivo ativo ou negar o acesso.

**Monitorar Spotify local** e **Verificar Spotify local** leem o título e o artista no app do Spotify deste
computador sem login na API (sessão de mídia do Windows; MPRIS no Linux). Conecte o Spotify para usar as ações
da API, inclusive os controles de fila e reprodução. As ações de player do Spotify também incluem escolha de
dispositivo, avanço na faixa, ordem aleatória, repetição e faixas recentes. Reconecte o Spotify para dar acesso
às músicas ouvidas recentemente se o seu login atual for anterior a essa ação.

### Onde fica o Spotify, e o que funciona sem o login

O Spotify está em **Integrações**: clique em **Configurar** no cartão dele para ver Client ID, Conectar,
Desconectar, **Monitorar Spotify local** e **Verificar Spotify local**. Ao escolher um gatilho ou subação, tudo
está em **Integrations > Spotify**:

- **Gatilhos**: conectado, desconectado, erro, sessão local conectada e desconectada, mudança de faixa,
  reprodução iniciada e pausada, e os de pedido de música (pedido, recusado, desfeito, pulado, voto para
  pular, bloqueado).
- **Subações**: Player (faixa atual, dispositivos, fila, tocar, pausar, próxima, anterior, avançar, volume,
  adicionar à fila, transferir a reprodução, ordem aleatória, repetição, estado da reprodução, tocadas
  recentemente), Song Requests (o pedido em si, desfazer, pular, votar para pular, bloquear, ler e limpar
  pedidos) e Library (curtir música).

O Spotify também é encontrado **sem o login**, pelo app deste computador (sessão de mídia do Windows; no Linux,
MPRIS). Ligue **Monitorar Spotify local** e o Streamerz vê a música que toca e se está tocando: os gatilhos de
mudança de faixa, reprodução iniciada e pausada e sessão local, e Get Current Track. Todo o resto precisa do
login (fila, busca, pedidos de música, volume, avanço, dispositivos, ordem aleatória, repetição, biblioteca):
essas subações dizem isso em `spotifyError`, e a página também diz.

### Pedidos de música

O Streamerz faz o que o Songify faz para o Spotify. Em **Ações**, escolha **Modelos** (ou abra
`Modelos > Pedidos de música (Spotify)`). Ele adiciona um grupo chamado Song requests, com o logo do Spotify como
ícone, e comandos para Twitch, YouTube e Kick:

| Comando | O que faz |
| --- | --- |
| `!sr song or link` (também `!ssr`) | Coloca na hora o melhor resultado na sua fila do Spotify e responde com a música, o lugar dela e quando toca |
| `!song`, `!next` | O que toca agora, o que vem depois e quem pediu |
| `!queue`, `!pos` | As próximas cinco músicas, e onde estão as músicas do próprio espectador |
| `!remove` | Desfaz o último pedido do espectador: a música é pulada quando começa. Um moderador pode acrescentar `@name` ou um número |
| `!skip`, `!voteskip` | Pular (moderadores por padrão; o espectador pode pular a música que pediu) e uma votação para pular |
| `!play`, `!pause`, `!vol 0-100` | Reprodução e volume (moderadores) |
| `!songlike` | Salva a música que toca nas suas curtidas (moderadores) |
| `!bansong` | Bloqueia de vez a música que toca e a pula (moderadores) |

Um pedido pode ser um nome (`firework katy perry`, `firework - katy perry` ou `katy perry - firework`), um link
de faixa do Spotify ou uma URI `spotify:track:`. Links de álbuns, artistas, playlists, episódios e links curtos
são recusados com uma mensagem. Entre os dez primeiros resultados do Spotify, é escolhido o melhor pelas palavras
do título e do artista, e um pedido sem resultado que combine vira "No track found".

Abra as **Configurações do grupo** para mudar quem pode pedir (todos, inscritos, VIPs ou moderadores), músicas
por espectador e por inscrito, quem não tem limite, a duração máxima, músicas explícitas (e quem ainda pode
pedi-las), espectadores, artistas e músicas bloqueados, quem pode pular, votos para pular e a espera entre
pulos, quem controla a reprodução, e todas as respostas. Uma resposta pode usar `%user%`, `%spotifyTitle%`,
`%spotifyArtist%`, `%spotifyPosition%`, `%spotifyTimeToPlay%`, `%spotifyList%`, `%spotifyRequestedBy%`,
`%spotifyVotes%`, `%spotifyVolume%` e `%spotifyError%`. O tempo de espera de um comando fica na página
**Comandos**.

O Spotify não deixa tirar uma música da fila, então uma música cujo pedido foi desfeito continua lá até tocar, e
aí o Streamerz a pula; ele olha o player a cada poucos segundos só enquanto uma música assim está esperando. Os
pedidos são guardados enquanto o Streamerz roda. É preciso ter Spotify Premium e o Spotify aberto em um
dispositivo (pode estar pausado: o Streamerz indica o dispositivo). Curtir músicas e a verificação de país
precisam de permissões que um login antigo não tem: escolha **Desconectar** e **Conectar** de novo uma vez. Sem
elas, os pedidos continuam funcionando.

**Desconectar** remove do Streamerz o login salvo. Para revogar a autorização do Spotify, remova o app dos apps
conectados da sua conta do Spotify.

## O editor

Clique no ícone da bandeja para abrir a janela. A página **Ações** lista suas ações por grupo; selecione uma para
ver os gatilhos e subações dela. Busque ações ou subações enquanto digita, use as barras de ícones compactas (ou
os menus do botão direito) para adicionar, editar, duplicar, ligar e desligar, testar, desfazer e refazer,
importar, exportar ou começar por **Modelos**, e arraste uma ação para um grupo ou arraste subações para
reordená-las ou colocá-las dentro de ramos If/Else e repetições. Clique duas vezes em qualquer coisa para
editá-la, e veja na barra **Detalhes**, embaixo à direita, as descrições e os argumentos de gatilhos e subações.
Os gatilhos e subações principais abrem em um formulário (ações, filas, temporizadores e comandos escolhidos
pelo nome; **Editar JSON** mostra o item bruto); os demais abrem como JSON. **Importar** aceita um texto de
importação do Streamer.bot (colado ou de um arquivo); **Exportar** cria um com as ações que você marcar, junto
com os comandos, temporizadores e filas que elas usam. Subações que não rodam no Streamerz são mantidas,
mostradas em cinza com `(not supported)` e puladas.

## Grupos de ações

Um grupo de ações guarda as ações e também o que elas compartilham: **ajustes**, **arquivos** e os **comandos e
temporizadores** que usam. Selecione um grupo (ou uma das ações dele) e escolha **Configurações do grupo**:

- Os **ajustes** são valores com nome que toda ação do grupo lê como `%group.name%`. Cada um tem um rótulo, um
  tipo (texto, linhas, inteiro, número, controle deslizante, booleano, escolha, cor, fonte ou duração, como
  `1:30:00` ou `1h 30m`), um padrão e uma descrição opcional. Os valores permanecem entre execuções, e um Set
  Argument chamado `group.name` atualiza o valor compartilhado.
- Os **arquivos** viajam com o grupo, como um overlay. Gerencie páginas de overlay `.html` e ajustes ao vivo na
  página **Overlays**, ou exporte o grupo inteiro como um pacote `.streamerz`. Veja [Overlays](docs/OVERLAYS.pt-BR.md).
- **Comandos e temporizadores** lista os que o grupo usa, para que exportar o grupo os leve junto.

Exportar uma ação de um grupo compartilha o grupo inteiro: ajustes (com os valores atuais), arquivos, comandos,
temporizadores e ícone. Ao importar, os ajustes são unidos pelo nome: valores importados substituem os de mesmo
nome e os outros valores existentes ficam. Isto é uma extensão do Streamerz ao formato de exportação, e o
Streamer.bot a ignora.

Use **Adicionar grupo**, **Renomear grupo** e **Excluir grupo** para gerenciar grupos (ou as ferramentas de
grupos). Renomear mantém tudo o que o grupo guarda. Excluir um grupo deixa as ações, comandos e temporizadores
sem grupo e apaga os ajustes, arquivos e ícone. Escolha **Definir ícone do grupo** para um PNG ou JPEG de até
1 MB; ele vai embutido nas exportações com um resumo SHA-256.

As ferramentas MCP `list_action_groups`, `manage_action_group`, `group_meta`, `set_group_meta`,
`group_variables`, `set_group_variables`, `action_group_icon`, `export_group`, `export_actions`,
`import_actions`, `save_group_files`, `list_templates`, `add_template`, `template_check`,
`template_export`, `template_inspect` e `template_import` fazem o mesmo. Importar ações que executam programas
exige confirmação explícita antes de definir `allowPrograms`.

## Overlays

A página **Overlays** serve páginas `.html` direto do servidor HTTP do Streamerz (ligue antes o **servidor HTTP**
em **Servidores**, porta `7474` por padrão) e alimenta essas páginas com chat ao vivo, alertas, contagens
regressivas, o que está tocando no Spotify local e ajustes de grupo por um único WebSocket, recarregando sozinha
sempre que você edita um arquivo no disco.

<p align="center">
  <img src="assets/screenshots/overlays.png" alt="A página Overlays" width="75%">
</p>

- **Exemplos**: adicione com um clique overlays prontos e comentados (`Clock`, `Now playing`, `Chat overlay`,
  `Flying chat`, `Alerts`, `TikTok gifts`, `Poll`, `Prize wheel`, `Chat dock`) e personalize.
- **Novo overlay** e **Abrir pasta**: comece um overlay em branco ou abra a pasta dele no seu editor; erros de
  script e linhas de `streamerz.log()` aparecem no **Registro** do Streamerz.
- **Adicionar ao OBS** e **Testar**: crie a fonte de navegador do OBS na cena ativa (ou copie a URL e os passos
  para o dock) e use **Testar** para enviar mensagens de chat, alertas, presentes ou faixas simulados só para as
  páginas abertas daquele overlay.
- **Importar** e **Exportar**: compartilhe um overlay inteiro (páginas, arquivos, esquema de ajustes, ações,
  comandos e temporizadores) como um arquivo `.streamerz`, com revisão de permissões antes de importar. Veja
  [Overlays](docs/OVERLAYS.pt-BR.md).

### Temporizador de subathon

Escolha **Overlays**, depois **Exemplos** e depois **Subathon**. Os arquivos incluídos têm quatro ações comuns
que usam a subação Countdown, ajustes para os tempos e a moeda das doações, e uma página com ajustes ao vivo de
cor, fonte, tamanho e rótulo. A contagem começa quando é adicionada, nunca passa do máximo e pausa enquanto o
Streamerz está fechado. Ela conta inscrições e renovações na Twitch, presentes individuais e para a comunidade,
e doações do Streamlabs na moeda escolhida. Rode a ação **Subathon: reset** para recomeçar.

Ligue o servidor HTTP (na página **Servidores**) e adicione o endereço do overlay como fonte de navegador do OBS:
`http://127.0.0.1:7474/overlays/Subathon/index.html`. Veja [Overlays](docs/OVERLAYS.pt-BR.md).

Para fazer o seu, crie um grupo, declare os ajustes, monte as ações com `%group.name%` nos campos, adicione os
arquivos que quiser e exporte para outras pessoas importarem e configurarem.

## Chat

- **Visão unificada ou separada**: veja todas as plataformas conectadas juntas, lado a lado, ou uma só, com os
  logos das plataformas, emblemas de cargo e cores dos nomes.
- **Emblemas e emotes completos**: emblemas da Twitch com as imagens da própria Twitch, emblemas de cargo da
  Kick, YouTube e TikTok, e emotes animados ou estáticos da Twitch, Kick, YouTube, BTTV, FFZ e 7TV, além dos
  emojis Unicode do Twemoji.
- **Seletor de emotes e `/commands`**: escolha entre os emotes do canal, os recentes e emojis por categoria, ou
  digite `/` nas caixas de chat da Twitch ou Kick para completar comandos. Clique com o botão direito em uma
  mensagem para copiá-la, ou clique em um nome para abrir o cartão do usuário (cargos, mensagens da sessão,
  variáveis e dados do canal).
- **Cartões ao vivo e conta de navegador do TikTok**: mensagens fixadas e enquetes ou palpites ativos aparecem
  no topo do chat. Ler a TikTok LIVE funciona sem login, e configurar a extensão de navegador opcional libera
  busca de canais, leitura autenticada e envio (veja [Chat](docs/CHAT.pt-BR.md)).

## Outras páginas

- **Ao vivo**: mude título, categoria e tags em todas as plataformas de uma vez e rode anúncios, marcadores e
  clipes (**Transmissão**); entre nas plataformas e nos bots (**Contas**); veja espectadores, citações e os
  créditos finais (**Comunidade**); revise e modere o chat (**Moderação**); faça enquetes e palpites
  (**Enquetes**) e recompensas do canal (**Recompensas**).
- **Automação**: automações prontas (**Modelos**), comandos de chat com respostas rápidas em **Texto da
  resposta** (**Comandos**), **Temporizadores**, observadores e acompanhamento de arquivos (**Arquivos**), sons e
  vozes (**Sons**), **Filas**, **Grupos** de usuários e **Plugins** WebAssembly em sandbox.
- **Conexões**: os servidores WebSocket, HTTP e UDP (**Servidores**), OBS Studio e Streamlabs Desktop (**Apps de
  live**), e Spotify, doações e outros serviços (**Integrações**).
- **Dados**: variáveis globais (**Globais**) e as últimas execuções de ações com os argumentos (**Histórico**).
- **App**: configuração guiada (**Início rápido**), **Configurações**, o módulo do OBS e a extensão de navegador
  (**Complementos**), assistentes de IA (**IA e MCP**), o **Registro**, **Falhas** e **Backups**.

## Como contribuir

O Streamerz é feito por uma pessoa e por quem ajuda. Tudo é bem-vindo: um relato de erro, uma palavra melhor no
seu idioma, uma correção, um recurso.

- **Achou um erro ou quer alguma coisa?** [Abra uma issue](https://github.com/PedroZamecki/streamerz/issues/new/choose).
  Uma falha? A página **Falhas** do Streamerz preenche o relatório para você.
- **Traduza:** [LOCALIZATION.md](LOCALIZATION.pt-BR.md).
- **Teste:** [docs/UNTESTED.md](docs/UNTESTED.md) lista o que ainda não foi testado de verdade (Windows,
  hardware MIDI e Stream Deck, alguns eventos ao vivo).
- **Programe:** [CONTRIBUTING.md](CONTRIBUTING.md) explica como compilar, testar e enviar um pull request;
  [DEVELOPING.md](DEVELOPING.md) explica como funciona por dentro; [PLAN.md](PLAN.md) tem as decisões e o que vem
  depois.
- **Achou um problema de segurança?** Por favor, não publique: [SECURITY.md](SECURITY.pt-BR.md).

Mais guias: [Chat](docs/CHAT.pt-BR.md), [Comandos de chat integrados](docs/COMMANDS.pt-BR.md), [Overlays](docs/OVERLAYS.pt-BR.md), [Filtros de rosto](docs/FACE-FILTERS.pt-BR.md),
[Integrações](docs/INTEGRATIONS.pt-BR.md) (Streamlabs Desktop, doações, webhooks, atalhos, arquivos),
[MCP](docs/MCP.pt-BR.md), [Plugins](PLUGINS.pt-BR.md), [o que cada efeito de chat faz](CHAT.pt-BR.md).

## Créditos

- Logos das plataformas: [Simple Icons](https://simpleicons.org) (CC0 1.0).
- Imagens de emoji: [Twemoji](https://github.com/jdecked/twemoji), do Twitter e colaboradores (CC-BY 4.0), carregadas do jsDelivr quando mostradas.
- Lista de emoji: [emoji-test.txt](https://unicode.org/Public/emoji/latest/emoji-test.txt) do Unicode (Unicode License v3).
- Apoio para assinatura no Windows: [SignPath.io](https://signpath.io) e [SignPath Foundation](https://signpath.org), quando configurado.

## Obrigado

Obrigado a todos que escreveram código, traduziram um idioma, relataram um erro ou sugeriram uma ideia.
Cada nome abaixo é de uma pessoa que deixou o Streamerz melhor.

<a href="https://github.com/PedroZamecki/streamerz/graphs/contributors">
  <img alt="Colaboradores" src="https://contrib.rocks/image?repo=PedroZamecki/streamerz">
</a>

## MCP (assistentes de IA)

`Streamerz --mcp` é um servidor [Model Context Protocol](https://modelcontextprotocol.io) em stdin/stdout que
comanda um Streamerz em execução pelo servidor WebSocket dele: estado, registro, ações, executar uma ação, listar
e disparar gatilhos, testar cenários offline, criar overlays, injetar mensagens de chat e ler o que teria sido
enviado. Inicie o Streamerz com `STREAMERZ_DEV=1` para ter as ferramentas de teste (aí ele guarda as respostas
de chat em vez de enviá-las). Ele conecta ao endereço das suas configurações (veja [Onde ficam as coisas](#onde-ficam-as-coisas)) ou a `STREAMERZ_URL`.

A página **IA e MCP** (em **App**) faz a configuração para você. Ela lista os agentes de IA instalados neste
computador (Claude Code, Codex, OpenCode, Gemini CLI, Antigravity, Cursor, Windsurf, VS Code, GitHub Copilot
CLI, Claude Desktop, Qwen Code, Kiro, Crush, Amp, LM Studio) e adiciona o Streamerz à configuração de um deles
com um clique, mantendo todo o resto do arquivo. **Abrir chat** abre um agente de terminal no seu terminal, já
configurado, em uma pasta com notas dizendo para que ele está ali. As ferramentas MCP `agents` e `agent_setup`
fazem o mesmo. Veja [docs/MCP.md](docs/MCP.pt-BR.md) para a referência completa das ferramentas e
[docs/ASK-AI.md](docs/ASK-AI.pt-BR.md) para o chat dentro do Streamerz.

- À mão, no Claude Code: `claude mcp add Streamerz -- /path/to/Streamerz --mcp` (o `.mcp.json` deste
  repositório aponta para `target/release/Streamerz` e uma instância de desenvolvimento na porta 8090).
- Outros clientes: comando `/path/to/Streamerz`, argumento `--mcp` (**Copiar config** na página IA e MCP
  mostra isso).
