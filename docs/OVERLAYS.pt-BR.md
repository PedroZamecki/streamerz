# Overlays

Um overlay é uma ou mais páginas `.html`, com os arquivos de que precisam ao lado (imagens, sons, fontes) e configurações que qualquer pessoa pode mudar sem mexer no HTML. O Streamerz o serve na porta do servidor HTTP e manda dados ao vivo para ele. Nada é fixo no código: você escreve as páginas (ou começa por um exemplo), e elas viajam num único arquivo `.streamerz` quando você as compartilha.

Um overlay não precisa de ações. Quando precisa (uma enquete iniciada por `!poll`, uma roleta que gira com `!spin`, uma doca de botões), um grupo de ações com o mesmo nome fica **conectado** a ele: veja "Overlays e ações".

## Criar um

1. Ligue o servidor HTTP (Servidores). A porta padrão é 7474.
2. Abra **Overlays** e clique em **Novo overlay**. Isso cria um overlay com uma página inicial, `index.html`,
   uma configuração e o `streamerz.d.ts` (os tipos de `window.streamerz`, para o editor sugerir nomes
   enquanto você digita). **Abrir pasta** mostra os arquivos: edite-os com qualquer editor, e a página
   aberta recarrega quando você salva.
3. Selecione a página, clique em **Adicionar ao OBS** e escolha a cena de destino, ou use
   **Copiar URL** e cole você mesmo numa fonte de navegador:
   `http://127.0.0.1:7474/overlays/<overlay>/<file>`
4. `http://127.0.0.1:7474/overlays` lista todos os overlays.

O endereço que o Adicionar ao OBS dá leva uma marca (`?streamerz=...`) feita com a chave desta própria
instalação: a página Transmissão reconhece a fonte como um dos seus overlays de onde quer que ela seja
servida (outro computador, uma porta trocada, `localhost`), e uma página salva em disco com
**Salvar como página** pelo token dentro dela. Um endereço sem a marca ainda vale neste computador,
para um overlay que você tem. Uma camada de overlay reconhecida ganha **Configurações**, **Controles**
(os controles ao vivo), **Testar** e **Editar** na página Transmissão.

**Meu visual** guarda seu nome, redes, duas cores e fontes, uma vez só. Todo overlay cujas configurações o
seguem muda junto, até você mudar aquela configuração no próprio overlay; **Também onde eu mudei** faz
todos voltarem a seguir. Veja "Estilo".

**Gerar overlay** cria um em três passos: um estilo, um tipo e depois os detalhes. Os seis estilos são feitos
de coisas diferentes, não só de cores diferentes: **Pôster** (tinta chapada, letras pesadas), **Quadrinhos**
(contornos grossos, retícula), **Fliperama** (pixels), **Colagem** (papel rasgado, fita adesiva, letra à mão),
**Cinema** (um letreiro de filme sobre a imagem) e **Art déco** (linhas douradas, um cinema dos anos trinta).
Cada um traz suas fontes e cores. **Página inteira** é a tela toda (16:9 ou 9:16) num só estilo, como uma
fonte de navegador só: escolha os widgets (moldura de câmera, chat, alertas, meta, tocando agora, enquete).
Cada um fica na sua própria caixa: as configurações dele têm Left, Top, Width e Height (pixels da tela) ao lado
das próprias opções, e um controle ao vivo com o nome dele liga ou desliga. Os dois ficam a um clique na
página Transmissão, então um widget é movido ou escondido sem sair dela.

**Página e permissões** define o nome de uma página, o tamanho que o Adicionar ao OBS dá a ela, se ela foi
feita para uma doca e o que as páginas do overlay podem pedir ao Streamerz. Para uma página de doca, o
**Adicionar ao OBS** mostra os passos no OBS (Painéis, Painéis de navegador personalizados) com o endereço já
copiado.

**Testar** manda dados inventados para as páginas abertas do overlay selecionado, e para mais nada: nenhum
chat, nenhuma ação e nenhum outro overlay os vê. Cada clique manda os próximos: uma mensagem de chat de outra
plataforma, outro tipo de evento (uma inscrição, um Super Chat, um presente, uma raid, um seguidor, um
cheer), um presente do TikTok cujo combo cresce e uma música com capa. Eles são montados como os de verdade,
então uma página que funciona com o Testar funciona ao vivo. Um modelo acrescenta os seus em `template.test`
(veja "Compartilhar um overlay").

## Overlays e ações

Um overlay e um grupo de ações são duas coisas. A página Overlays lista overlays; a página Ações lista
grupos de ações. Quando um de cada tem o mesmo nome, eles ficam **conectados**: as páginas do overlay podem
executar as ações do grupo (`streamerz.run`, com a permissão `actions.run`), as ações leem as configurações
do overlay como `%group.name%`, e os dois são compartilhados juntos num arquivo.

- Na página Overlays, a coluna **Ações conectadas** mostra uma corrente e o que o grupo contém.
  **Conectar a ações** dá ao overlay um grupo novo e vazio com o nome dele, ou pega um grupo que você já
  tem (as ações, comandos, temporizadores e configurações dele passam para o nome do overlay, então o
  endereço da página continua o mesmo). **Desconectar** tira o grupo de Ações: as ações continuam lá sem
  grupo, e o overlay fica com suas páginas e configurações.
- Na página Ações, um grupo conectado tem uma corrente à direita. Ao excluí-lo, o aviso diz que há um overlay
  conectado, e só o grupo vai embora: o overlay continua na página Overlays.
- Excluir a última página de um overlay exclui o overlay; as ações conectadas a ele nunca são excluídas.

Dos exemplos, Subathon, Top gifters, Poll, Prize wheel e Buttons dock vêm com ações; os outros são só overlays.

## Trabalhar numa página

O OBS e o editor mostram o primeiro desenho junto com as configurações, fontes, imagens e o histórico do chat.
Se a sua página desenha depois de uma leitura assíncrona, chame `streamerz.waitFor(draw())` logo no começo,
onde `draw` devolve uma promise. A página fica transparente até estar pronta, por no máximo quatro segundos.
`await streamerz.ready` espera esse momento. Uma página sem nenhum ouvinte continua sem abrir conexão.

**Abrir pasta** mostra os arquivos do overlay. Edite-os com qualquer editor: quando um arquivo é salvo, as
páginas abertas daquele overlay recarregam sozinhas, no OBS e no navegador, então não há nada para atualizar.
A pasta só é vigiada pelo sistema enquanto uma das páginas dela está aberta.

Um erro no script da página aparece no **Registro** como `Overlay <name>: <what went wrong> (line N)`, com
a linha do seu arquivo (o OBS não tem console para olhar). `streamerz.log(text)` também escreve uma linha ali.

**Inspecionar** mostra o que o overlay está fazendo agora: as páginas abertas e o que cada uma escuta, o que
elas registraram e seus erros, e as últimas mensagens enviadas a elas. É o primeiro lugar para olhar quando
uma página não mostra nada.

Um arquivo que você mesmo põe na pasta (uma imagem, um som, uma segunda página) já é do overlay na hora: ele
é servido, e entra na lista de arquivos (e no que você compartilha) a partir da próxima vez que salvar ou em
**Atualizar**.

**Guia** (o livro, acima da lista) abre este guia pelo próprio Streamerz, em
`/overlays/-/guide`, então é o guia da versão que você está usando.

## Exemplos

**Exemplos** (no topo da página Overlays) lista os overlays que vêm com o Streamerz. **Adicionar** põe um
aqui (com as ações, nos que têm); daí em diante ele é seu: mude as configurações, ou clique em
**Abrir pasta** e edite a página. Cada um é curto e comentado, feito para ser lido:

| Exemplo | Mostra | Usa |
|---|---|---|
| Relógio (Clock) | A hora do dia | só configurações, o mais simples |
| Subathon | Uma contagem regressiva que cresce com inscrições da Twitch, presentes da comunidade e doações correspondentes, mesmo com a página fechada | ações de contagem, `streamerz.countdown`, configurações de duração, cor e fonte |
| Contador de espectadores (Viewer counter) | Os espectadores de cada plataforma e o total, subindo e descendo | o tópico `viewers`, uma configuração `platforms` |
| Intervalo comercial (Ad break) | Um selo com o tempo que falta enquanto a Twitch toca um anúncio | o tópico `ad`, contando a partir da hora do fim |
| Tocando agora (Now playing) | A música do app do Spotify neste computador: capa, título, artista e uma barra que a acompanha. Três layouts, com a cor de destaque tirada da capa | `streamerz.song`, `streamerz.position` (não precisa de login no Spotify) |
| Overlay de chat (Chat overlay) | O chat de todas as plataformas como a página Chat o desenha: selos, emotes de todos os provedores, respostas, eventos | `streamerz.chat`, `streamerz.alerts`, `streamerz.line` |
| Chat voador (Flying chat) | As mensagens atravessam a tela, da direita para a esquerda (danmaku) | `streamerz.chat`, `streamerz.line` |
| Mural de emotes (Emote wall) | Os emotes do chat sobem pela tela, com limite por mensagem e na tela; a moderação os remove | `streamerz.chat`, imagens de emotes já resolvidas, transformações CSS |
| Maiores presenteadores (Top gifters) | Inscrições de presente da Twitch, contadas por ações com a página fechada; mude Period para começar do zero | valores persistentes do grupo, `streamerz.onSettings`, sem escrita pela página |
| Créditos da live (Credits roll) | Nomes escolhidos da live rolam uma vez ou em repetição | uma leitura HTTP de `/GetCredits`, uma `list` de seções, uma animação do navegador |
| Fila de pedidos de música (Song request queue) | Os próximos pedidos do modelo de ação Pedidos de música (Spotify), ou de outro modelo | `streamerz.on`, o tópico `songrequests.queue` ou um array publicado por você |
| Alertas (Alerts) | Um cartão para cada seguidor, inscrição, presente, cheer, Super Chat, raid e recompensa, na cor da plataforma, com quem fez | `streamerz.alerts`, `streamerz.avatar`, `streamerz.logo` |
| Caixa de alertas (Alert box) | Todos os alertas de todas as plataformas do jeito que você montar: regras com condições (bits, espectadores, meses, moedas), uma imagem, GIF ou vídeo, um som e um texto cada, em fila, no lugar e com as animações que você escolher; pause, pule e repita por uma ação | `streamerz.alerts` com `kind` e `args`, uma `list` de regras, sons e imagens do overlay, um tópico de controle, CSS e HTML seus |
| Presentes do TikTok (TikTok gifts) | Cada presente na sua live do TikTok, com uma contagem que cresce ao longo do combo | `streamerz.event("TikTok.Gift")` |
| Enquete (Poll) | Uma enquete para todas as plataformas: `!poll Question \| One \| Two`, e o público vota digitando um número. Vem com os comandos, as ações e uma doca para controlar | tópicos definidos por uma ação, `streamerz.chat`, `streamerz.say`, uma segunda página |
| Roleta de prêmios (Prize wheel) | Uma roleta com fatias suas, cada uma com suas chances. `!spin` a gira e o resultado vai para o chat | um tópico definido por uma ação, uma configuração `list` |
| Painel de chat (Chat dock) | O chat com uma caixa para escrever, para uma doca do OBS | `streamerz.chat`, `streamerz.say`, uma página de doca |
| Barra de meta (Goal bar) | Uma barra que enche com seguidores, inscrições, cheers ou moedas do TikTok, e mantém a contagem entre reinícios | `streamerz.alerts` com `kind` e `args`, `streamerz.set`, `streamerz.testing` |
| Começando em breve (Starting soon) | Uma tela inteira com a sua imagem, uma contagem regressiva e música | configurações `file` (uma imagem e um som) |
| Painel de botões (Buttons dock) | Uma doca com um botão para cada ação conectada a ele, e um banner que os botões mostram | `streamerz.actions`, `streamerz.run`, uma configuração `action`, duas páginas |
| Faixa de cena (Scene banner) | Um título para cada cena do OBS, mostrado quando a cena muda | o evento `Obs.SceneChanged`, uma `list` de cenas, `textStyle`, `gradient`, `position` e duas configurações `animation` |
| Botões de som (Sound board) | Uma doca de botões que tocam os sons do overlay por uma fonte de navegador, para o OBS mixá-los separados | uma página de doca, um tópico, uma segunda página que só toca sons |
| Ler o chat em voz alta (Read chat aloud) | O chat falado na fonte de navegador, uma mensagem depois da outra, com uma legenda de quem está sendo lido | `streamerz.chat`, `streamerz.speak` (`voice.speak`), controles ao vivo Reading e Skip |
| Camadas de estúdio (Studio layers) | Chat, alertas de eventos e uma moldura de câmera como fontes separadas do OBS, ou um layout inteiro | Uma configuração Style compartilhada, opções de URL por fonte, controles para limpar o chat e pular alerta |
| Contagem até (Countdown to) | Conta até um dia e hora e então avisa com um som; Try the end mostra agora | configurações `datetime`, `textStyle`, `position`, `animation`, `gradient`, `percent`, `sound` e `button`, `streamerz.css`, `streamerz.place`, `streamerz.animate` |
| Rabiscos (Doodles) | Desenhado à mão com um marcador: um gato que acena, segura uma caneca e abraça um coração, janelas, adesivos, letras gordinhas | Seis cenas nas duas orientações, chat, alertas sonoros e nomes de apoiadores guardados; segue o Meu visual |
| Naturalista (Naturalist) | Gravuras recortadas de flores, pássaros e borboletas que batem as asas; a tela de espera é um cartão-postal cujo carimbo faz a contagem | o mesmo |
| Arcana | Uma mesa de tarô: cartas de 1909 que viram a cada alerta, uma roda celeste, uma vela que queima junto com a contagem, um corvo | o mesmo |
| Cidadezinha (Tiny Town) | Uma vila em pixel art: seus espectadores andam por ela quando falam no chat, uma raid chega marchando, de dia, ao entardecer ou à noite | o mesmo, e uma página só com os moradores |
| Primeira página (Front Page) | Um jornal impresso enquanto você faz a live: a câmera é a foto dele, o chat escreve cartas ao editor, um alerta é uma edição extra que chega girando | o mesmo, com posições de câmera e sons de alerta próprios |
| Partidas (Departures) | O saguão de uma estação: um painel de plaquetas anuncia cada alerta, o chat é impresso em bilhetes, um trem passa enquanto esperam | o mesmo |
| Escotilha (Porthole) | Dentro de um submarino: uma câmera redonda, o chat do lado de fora de uma segunda janela, e quem chega é um contato no sonar | o mesmo |
| Abrem-se as cortinas (Curtain Call) | Um teatro: a câmera é o palco inteiro, o chat são as primeiras filas, e a cortina se fecha para um letreiro de lâmpadas | o mesmo |
| Encarte (Liner Notes) | Uma audição em vinil. Um disco desliza para fora da capa impressa, o chat preenche o encarte e os alertas chegam em fita adesiva. | o mesmo |
| Controle de missão (Mission Control) | Uma mesa de controle de voo com um plano de voo em papel, uma tela de rastreamento, chaves e chamadas de rádio do chat. | o mesmo |
| Feira noturna (Night Market) | Um balcão de lámen ao anoitecer. Lanternas balançam sobre a cortina da loja, o vapor sobe da sopa e o chat preenche as comandas. | o mesmo |
| Matrix | Chuva de código verde, uma contagem em terminal e uma câmera com as redes se alternando | Seis cenas nas duas orientações, chat, alertas sonoros e nomes de apoiadores guardados |
| Arrebol (Afterglow) | Estrelas cadentes sobre um pôr do sol neon, um sol listrado e molduras azul elétrico | Seis cenas nas duas orientações, chat, alertas sonoros e nomes de apoiadores guardados |
| Campina (Meadow) | Uma casinha na encosta, pétalas ao vento e plaquinhas de papel creme | Seis cenas nas duas orientações, chat, alertas sonoros e nomes de apoiadores guardados |

A lista de exemplos mostra os nomes em português. O overlay adicionado fica com o nome em inglês, o que está entre parênteses.

Doodles, Naturalist, Arcana, Tiny Town, Front Page, Departures, Porthole, Liner Notes, Mission Control, Night Market e Curtain Call são **conjuntos**: eles compartilham
`assets/examples/kit` (a contagem, os nomes, a fila de alertas, o chat e as cenas) e cada um traz só o seu desenho em
`theme.js` e `theme.css`. Um conjunto também pode trazer o próprio `scenes.json`, para pôr a câmera em outro lugar, e uma
`sound(alert, {tone, noise})` que toca os alertas com algumas notas no lugar da sineta do kit; o volume é a mesma
configuração. Os quatro primeiros usam imagens em domínio público ou CC0, creditadas no `CREDITS.txt` de cada um; os outros
são desenhados pelo próprio código.

O código-fonte deles está em `assets/examples/<name>`: um `template.json` e uma pasta `files`, exatamente o que um
arquivo `.streamerz` contém quando descompactado. `dev/test-examples.mjs` abre cada um num navegador.

O **Alert box** é montado inteiro nas Configurações. Cada linha de **Rules** é um alerta: When (o tipo de
evento), From (uma plataforma ou Any), At least e At most (os bits de um cheer, os espectadores de uma raid,
as inscrições de um pacote de presentes, os meses de uma renovação, o valor de um Super Chat, as moedas de um
presente do TikTok; 0 em At most não tem limite), o Text (com `%user%`, `%amount%`, `%event%`, `%message%`,
`%gift%`, `%months%`, `%tier%`, `%coins%` e `%platform%`), um Picture e um Sound (arquivos do overlay, como
`img/star.svg`, um som que vem com o Streamerz, como
`sounds/follow.wav` ([a lista](SOUNDS.pt-BR.md#sons-que-vêm-com-o-streamerz)), ou endereços da web; um vídeo toca sem som), o Volume, os
Seconds que ele fica e um Weight. A primeira regra que combina toca, ou uma das que combinam, pelo peso.
Ponha seus arquivos na pasta dele (**Abrir pasta**) e cite-os numa regra. A fila mostra um alerta por vez,
vários juntos ou só o mais novo; um pacote de presentes é um alerta só e um combo do TikTok cresce no mesmo
cartão (com essa configuração desligada, ele aparece uma vez, quando termina). Uma ação o controla com a
subação **Overlay**: tópico `alertbox`, valor `{"do": "pause"}` (ou `resume`, `skip`, `replay`, `clear`,
`mute`, `unmute`), e a caixa diz o que está fazendo no tópico `alertbox.state`. **Extra CSS** e **Card HTML**
mudam a aparência sem mexer na página.

O Subathon começa quando é instalado. Execute **Subathon: reset** em Ações para aplicar um novo tempo inicial.
O máximo é aplicado no próximo reinício ou acréscimo. A configuração Clock ID dele liga a página às ações;
dê IDs diferentes a relógios independentes. Presentes da comunidade contam a quantidade uma vez, e
as doações precisam ser na moeda configurada.

O Top gifters conta os presentes da Twitch, avulsos e da comunidade, uma vez por presente. Os totais são
guardados pelo ID do espectador, então duas pessoas com o mesmo nome continuam separadas. As ações os salvam
mesmo com a página fechada. Period seleciona um placar salvo; aumente o número para um placar novo, ou volte
para um número anterior. Testar mostra totais inventados na página sem guardá-los.

O Song request queue é só um painel de exibição. Adicione **Pedidos de música (Spotify)** em Ações e configure
o Spotify para aceitar pedidos. O tópico embutido `songrequests.queue` é um array de `{title, artist, user, uri}`.
As ações de pedido, as remoções, a limpeza e o observador de mídia local que já existe o atualizam. A música
atual e os pedidos retirados ficam de fora. Uma página aberta mais tarde recebe o estado atual. A API do
Spotify só é lida com o Spotify ativado, pedidos pendentes e alguém escutando a fila, quando a faixa muda;
não há temporizador consultando a fila. Se o app local do Spotify não estiver disponível, o próximo comando
de pedido atualiza a fila conhecida. Outro modelo pode usar `streamerz.publish("my.queue", rows)` e definir
o Topic do painel como `my.queue`.

O Credits roll lê `/GetCredits` uma vez ao abrir. As linhas de seção dele citam campos como
`events.follows` ou `users.moderators`. Reabra a página para ler créditos novos. Testar entrega créditos
inventados à página sem mudar os registros da live.

## Compartilhar um overlay

Em Overlays, selecione uma página e clique em **Exportar**. Isso grava um arquivo `.streamerz` com tudo o que
o overlay tem: as páginas e arquivos, as configurações (os padrões, a menos que você marque os valores
também) e as ações, comandos e temporizadores conectados. Um overlay sem ações é compartilhado do mesmo
jeito. Se algo merece uma olhada antes (sem descrição, um link para um arquivo que não existe, uma permissão
que uma página usa mas o overlay não pede, um texto que parece uma senha de acesso), ele avisa.

O arquivo é um zip: `template.json` (o que ele é), `actions.json` e `files/`. Qualquer um pode abri-lo e
guardar a pasta no git.

Uma configuração em `template.json` (`meta.variables`) tem um `name`, um `label`, um `default` e um `kind`, e o
formulário de configurações desenha cada tipo com seu próprio controle:

| Tipo | Guarda | Desenhado como |
| --- | --- | --- |
| `text` | texto; `accept` é `ai.agents` ou `ai.models` para uma das IAs conectadas | uma caixa, ou a lista |
| `lines` | texto de várias linhas (uma lista, um item por linha) | uma caixa alta |
| `integer`, `number` | um número | uma caixa |
| `slider` | um número de `min` a `max`, em passos de `step` | um controle deslizante, com o valor |
| `boolean` | verdadeiro ou falso | uma caixa de seleção |
| `choice` | uma das `options` | uma lista |
| `color` | `#rrggbb`, ou `#rrggbbaa` quando transparente | um seletor de cor: uma paleta, ou matiz, saturação, luminosidade e opacidade |
| `font` | o nome de uma fonte, vazio para a do sistema | uma lista das fontes instaladas aqui, filtrada ao digitar |
| `duration` | milissegundos | uma caixa, digitada como `h:mm:ss` |
| `file` | um dos arquivos do overlay, ou um endereço da web (vazio: nenhum); `accept` é `image`, `sound`, `video` ou `font` | os arquivos desse tipo para escolher, ou um digitado ou achado com Procurar (um arquivo deste computador é copiado para o overlay) |
| `platforms` | uma lista de `twitch`, `youtube`, `kick`, `tiktok` | uma caixa de seleção com o logo de cada um |
| `action` | o id de uma das ações conectadas ao overlay (vazio: nenhuma) | uma lista dessas ações |
| `list` | linhas: uma lista de objetos com um valor para cada uma das suas `columns` | uma caixa com uma linha por item, as células entre barras: `Pizza \| 2` |
| `date` | um dia, `YYYY-MM-DD` (vazio: nenhum) | uma caixa com Hoje, Amanhã e Semana que vem embaixo |
| `time` | uma hora do dia, `HH:MM` | uma caixa, com os `presets` que você der embaixo |
| `datetime` | um momento, em milissegundos desde 1970 (0: nenhum) | uma caixa digitada como `YYYY-MM-DD HH:MM`, `+15m` ou `20:00`, com Em 15 minutos, Em 1 hora e Hoje às 20:00 (ou os seus `presets`) |
| `range` | `[from, to]`, entre `min` e `max` | um controle deslizante com duas alças |
| `percent` | um número de 0 a 100 | um controle deslizante com % |
| `position` | `{anchor, x, y}`: um de nove lugares (`top-left`, `top`, `top-right`, `left`, `center`, `right`, `bottom-left`, `bottom`, `bottom-right`) e os pixels a partir dele | uma grade 3 por 3 e duas caixas; `streamerz.place(el, value)` põe um elemento ali |
| `size` | `{width, height}` em pixels | duas caixas e Manter proporção |
| `animation` | `{name, durationMs, delayMs, easing}`, o nome sendo um de `none`, `fade`, `slide-up`, `slide-down`, `slide-left`, `slide-right`, `zoom`, `pop`, `bounce`, `flip`, `shake` | duas listas, duas caixas e Reproduzir (toca de novo nas páginas); `streamerz.animate(el, value)` a toca |
| `easing` | um easing de CSS (`ease-out`, `cubic-bezier(...)`) | uma lista |
| `gradient` | CSS: `linear-gradient(90deg, #7c3aed, #db2777)` | duas cores, um ângulo e uma barra que as mostra |
| `textStyle` | `{font, size, weight, color, outline, outlineColor, shadow}` | um grupo de controles; `streamerz.css(value)` dá o CSS |
| `sound` | `{file, volume}`: um dos sons dele e o volume (0 a 100) | os sons dele para escolher ou Procurar, um volume e Reproduzir |
| `event` | uma lista de tipos de evento (`follow`, `sub`, `resub`, `giftsub`, `giftbomb`, `cheer`, `raid`, `superchat`, `supersticker`, `member`, `gift`, `share`, `reward`, `powerup`, `announcement`, como o `streamerz.alerts` os chama) | uma caixa de seleção com um ícone para cada |
| `reward` | `{platform, id, title}` (vazio: nenhuma) | as recompensas dos canais da Twitch e da Kick |
| `gift` | `{id, name, coins, picture}` (vazio: nenhum) | os presentes do TikTok com suas imagens, filtrados ao digitar |
| `usergroup` | o nome de um grupo de usuários | uma lista dos grupos de usuários |
| `scene`, `source` | o nome de uma cena ou fonte no OBS | uma lista delas com o OBS conectado, uma caixa sem ele |
| `code` | texto; `accept` é `css`, `html` ou `js` | uma caixa alta com fonte de largura fixa |
| `json` | qualquer valor | uma caixa conferida como JSON |
| `button` | nada | um botão: ao clicar, publica o tópico `<overlay>.<name>` (`streamerz.on("Clock.reset", (v, old) => ...)`) |
| `hidden` | qualquer valor | não é desenhado: guardado e compartilhado com o overlay |

`duration`, `time` e `datetime` aceitam `presets`, os valores a um clique embaixo da caixa, escritos como
são digitados: `"presets": ["30s", "1m", "5m"]`.

Todo overlay também tem **CSS extra**, em Código no fim das configurações: CSS que o Streamerz põe nas
páginas depois do delas, então um visual muda sem abrir os arquivos.

Uma configuração `file` chega à página como o endereço em que é servida, então vai direto num `<img>`, num
`<audio>` ou num `url()` do CSS. Uma `list` declara suas `columns`, cada uma sendo uma configuração de um
tipo simples (`text`, `integer`, `number`, `slider`, `boolean`, `choice`, `color`, `duration`) cujo
`default` preenche uma célula deixada de fora:

```json
{"name": "slices", "label": "Slices", "kind": "list",
 "columns": [{"name": "label", "label": "Slice", "kind": "text", "default": ""},
             {"name": "weight", "label": "Chances", "kind": "integer", "default": 1}],
 "default": [{"label": "100 points", "weight": 2}, {"label": "Nothing", "weight": 1}]}
```

`description` aparece quando o ponteiro para sobre o rótulo, e `section` põe um título acima da
configuração, para as que vêm dali em diante. `showIf` mostra uma configuração só quando outra (uma escolha
ou uma caixa de seleção) tem um valor: `"showIf": {"setting": "look", "is": "Custom color"}`.

### A aba Alertas

Uma caixa de alertas (um overlay cujas regras são uma configuração `list` chamada `rules`, como o exemplo
Alert box) ganha uma aba **Alertas** na sua página: uma linha para cada regra com a imagem, **Tocar esta
regra** (um evento inventado que combina com ela, na prévia), Editar, Mover para cima e Excluir, e
**Adicionar uma regra**. O formulário da regra tem as colunas dela: quando e de onde, as quantidades, o
texto, uma imagem e um som escolhidos entre os arquivos do overlay (ou trazidos com Procurar), e **Say
aloud** com uma **Voice**: palavras faladas depois do som por uma voz deste computador (a página precisa de
`voice.speak`). As mudanças são um rascunho, como em Configurações: a prévia as mostra na hora e Salvar as
manda para o OBS.

Uma coluna acrescentada a uma configuração `list` depois de as regras terem sido salvas não é problema: uma
linha salva sem célula para a coluna nova usa o padrão da coluna.

### Controles ao vivo

Configurações são o que se ajusta antes de entrar ao vivo; **controles** são o que se muda durante a live. Um
overlay os declara em `meta.template.controls`:

```json
"controls": [
  {"name": "show", "label": "Show", "kind": "toggle", "default": true},
  {"name": "speed", "label": "Speed", "kind": "slider", "min": 1, "max": 10, "default": 5},
  {"name": "spin", "label": "Spin", "kind": "button", "icon": "rotate-cw"}
]
```

Tipos: `button`, `toggle`, `slider` (com `min`, `max`, `step`), `choice` (com `options`), `number`,
`text` e `color`. Eles são definidos pela aba **Ao vivo** do overlay, pela doca dele (a aba Ao vivo mostra o
endereço: no OBS, Docas, Docas de navegador personalizadas), por uma ação (**Set Overlay Control**, 99881),
por uma página (`streamerz.control.set`) ou por um assistente (`overlay_control`). Cada mudança chega a todas
as páginas do overlay na hora e dispara **Overlay Control Changed** (99881) com `overlay`, `control`,
`value`, `old` e `from` (`window`, `dock`, `action`, `page`, `mcp`). Os valores são mantidos entre reinícios,
separados das configurações: compartilhar o overlay compartilha os controles e seus padrões, nunca o que
eles guardam agora. O exemplo Countdown to tem três.

`meta.template.test` é o que o Testar acrescenta para este overlay: `{"topics": {"name": value}, "events":
[["Chat.Line", {...}]]}`. O exemplo Poll começa uma enquete inventada e vota nela desse jeito.

Para receber um, clique em **Importar** e informe o caminho do arquivo ou o endereço `https`. Antes de
qualquer mudança, você lê o que ele contém, o que as páginas dele podem fazer e se ele é novo, atualiza um
que você tem (o que você configurou fica) ou substitui um com o mesmo nome.

Uma atualização mantém seus valores e o que você mesmo mudou: arquivos, ações, comandos e temporizadores em
que você não mexeu recebem a versão nova, e os novos chegam desligados. Uma versão mais antiga que a sua só é
instalada depois de perguntar.

Se uma versão nova sua renomeia uma configuração, diga isso em `meta.template.migrations`, uma vez para cada versão anterior:
`{"1.0.0": {"addedReply": "msgAdded"}}` passa para `msgAdded` o que quem está na 1.0.0 tinha em `addedReply`.

## Na página

O Streamerz acrescenta `window.streamerz` ao topo da página:

```html
<div id="n"></div>
<script>
  streamerz.on("viewers", v => n.textContent = v.total);
</script>
```

| Chamada | O que faz |
| --- | --- |
| `streamerz.settings` | As configurações do overlay (`%group.name%` nas ações), então cores, textos e tamanhos são editados no Streamerz e não no HTML. Uma configuração `file` é o endereço para carregar. |
| `streamerz.on(topic, fn)` | `fn(value, old)` roda com o valor atual do tópico e depois a cada mudança. `old` é verdadeiro para o valor de antes de a página abrir: uma página que age numa mudança (girar a roleta) o ignora. |
| `streamerz.event("Source.Type", fn)` | `fn(data)` roda para qualquer evento do Streamerz, como `Twitch.Follow`. `Twitch.*` é todo evento de uma origem. Use `streamerz.song()` para a música atual. |
| `streamerz.offEvent("Source.Type", fn)` | Remove aquele callback. A página deixa de pedir o evento quando o último callback dele é removido. |
| `streamerz.onSettings(fn)` | `fn(settings)` agora e sempre que uma configuração muda no Streamerz, sem recarregar. |
| `streamerz.speak(text, {voice, speed, pitch})` | Resolve com um `<audio>` do texto falado por uma voz deste computador (a voz padrão quando nenhuma é dada), para a página tocar no ritmo do que mostra. Precisa de `voice.speak`. |
| `streamerz.control(name, fn)` | `fn(value, old)` com o valor atual de um controle ao vivo (old é undefined) e a cada mudança; um botão a chama quando é clicado. `streamerz.control.set(name, value)` define um, para manter um toggle em sintonia com a página. |
| `streamerz.controls` | Os valores atuais dos controles ao vivo, por nome. |
| `streamerz.place(el, position)` | Põe um elemento onde uma configuração `position` manda, em posição absoluta, com a largura do conteúdo. |
| `streamerz.animate(el, animation, {out})` | Toca uma configuração `animation` num elemento (ao contrário com `out: true`, para sair); resolve quando termina. Recebendo a própria configuração (`s.enter`), o Reproduzir do formulário a toca de novo. |
| `streamerz.css(textStyle)` | Uma configuração `textStyle` como CSS: `el.style.cssText += streamerz.css(s.title)`. |
| `streamerz.countdown(id, fn)` | O `{running, remainingMs, deadlineMs, maxMs}` de uma contagem agora e a cada mudança. Conte a partir de `deadlineMs` na página: nenhum tique é enviado. |
| `streamerz.chat(fn, {history, removed})` | Toda mensagem de chat de toda plataforma conectada, no momento em que chega (também o que você envia pelo Streamerz), como a página Chat a mostra: `{platform, user, userId, color, badges: [{label, url, art, icon, text, back, edge, after}], text, parts: [{t}` ou `{e, u, big, w}], time, msgId, avatar, reply, broadcaster, moderator, vip, subscriber, action, gif, picture, tag}`. A cor do nome já vem legível e os emotes de todos os provedores (o da plataforma, 7TV, BetterTTV, FrankerFaceZ) já vêm encontrados. `history` entrega as mais novas primeiro; `removed` recebe `{platform, msgId, userId}` quando um moderador apaga uma mensagem ou as mensagens de um usuário, e com os dois ids vazios quando limpa o chat da plataforma. Precisa de `chat.read`. |
| `streamerz.alerts(fn, {history})` | O que acontece nos canais, em toda plataforma: um seguidor, uma inscrição, um presente, um cheer, um Super Chat, uma raid, uma recompensa. Uma linha de chat com `{event` (o que aconteceu, em palavras)`, icon` (um nome do Lucide: `star`, `gift`, `swords`, `user-plus`, `gem`...)`, accent, cost, picture, text}`. O que acontece agora também traz aquilo com que uma página conta: `kind` (`follow`, `sub`, `resub`, `giftsub`, `giftbomb`, `cheer`, `raid`, `superchat`, `supersticker`, `member`, `gift`, `share`, `reward`, `powerup`, `streak`, `announcement`, `timeout`, `ban`), `trigger` (o nome do gatilho) e `args` (os argumentos dele: `bits`, `viewers`, `gifts`, `coins`, `amount`...). Um combo do TikTok (`giftType` 1) vem uma vez a cada passo em que cresce, com `repeatEnd` verdadeiro só no último: conte esse. Precisa de `alerts.read`. |
| `streamerz.line(line, {platform, time, avatar, badges})` | Uma linha de chat ou um alerta como elemento, desenhado como a página Chat o desenha, para o CSS da página vestir: `.sz-line` contendo `.sz-reply`, `.sz-what` (um evento), `.sz-head` (`.sz-platform`, `.sz-time`, `.sz-avatar`, `.sz-badge` (e `.sz-pill` para uma etiqueta com palavras, como as do TikTok), `.sz-name`), `.sz-text` (com `.sz-emote`) e `.sz-picture`. O que a pessoa no chat digitou entra como texto, nunca como HTML. |
| `streamerz.words(line)` | Só a mensagem, como nós, com os emotes como imagens. |
| `streamerz.avatar(line)` | Uma Promise da foto de quem escreveu uma linha ou causou um evento (`""` quando não há). YouTube e TikTok a mandam junto; Twitch e Kick são consultados uma vez por pessoa. |
| `streamerz.song(fn)` | A música do app do Spotify neste computador, a cada mudança (uma música nova, uma pausa, um salto): `{title, artist, album, cover, playing, durationMs, positionMs, at}`. É o tópico `song`. O player só é observado enquanto uma página escuta, sem login e sem temporizador. |
| `streamerz.position(song)` | Onde a música está agora, em milissegundos: conte a partir daí, nada é enviado enquanto a música apenas toca. |
| `streamerz.logo(name)`, `streamerz.icon(name, color)`, `streamerz.asset(path)` | O endereço de uma imagem que o Streamerz tem: o logo de uma plataforma, um ícone Lucide numa cor, ou qualquer uma delas pelo caminho (veja "Imagens"). |
| `streamerz.platforms` | O `{name, color}` de cada plataforma. |
| `streamerz.run(action, args)` | Põe na fila uma ação conectada ao overlay, por nome ou id. Precisa de `actions.run`. |
| `streamerz.actions()` | Uma Promise das ações conectadas ao overlay, `[{id, name, enabled}]`, para uma página que as oferece como botões. Precisa de `actions.run`. |
| `streamerz.say(text, {platform, bot})` | Envia para o chat, em toda plataforma conectada por padrão. Precisa de `chat.send`. |
| `streamerz.set(name, value)`, `streamerz.get(name)` | Um valor do overlay, mantido entre reinícios e lido pelas ações como `%group.name%`. Escrever precisa de `values.write`. |
| `streamerz.publish(topic, value)` | Define um tópico para toda página que escuta com `on()`. |
| `streamerz.log(text)` | Uma linha no registro do Streamerz (o OBS não tem console para olhar). |
| `streamerz.lang` | O idioma em que o Streamerz está (`en-US`, `pt-BR`), para uma página que escreve as próprias palavras. |
| `streamerz.testing` | Verdadeiro enquanto a página trata o que o **Testar** mandou: uma página que mantém uma contagem (a Goal bar) a mostra mas não a guarda. |
| `streamerz.preview` | Verdadeiro numa página aberta como prévia (o endereço termina em `?preview=1`): ela mostra as configurações que estão sendo mudadas antes de serem salvas, e recarrega sozinha quando não segue `onSettings`. As páginas do OBS mantêm as salvas. |

As chamadas que pedem algo ao Streamerz devolvem uma Promise, rejeitada com o motivo quando recusadas.

```html
<div id="clock"></div>
<script>
  let c;
  streamerz.countdown("the-countdown-id", state => c = state);
  setInterval(() => {
    if (!c) return;
    const ms = c.running ? Math.max(0, c.deadlineMs - Date.now()) : c.remainingMs;
    clock.textContent = new Date(ms).toISOString().slice(11, 19);
  }, 250);
</script>
```

A página só se conecta se pedir alguma coisa, com um WebSocket na mesma porta
(`/overlays/events`), e reconecta sozinha quando o Streamerz reinicia. WebSocket e não
eventos enviados pelo servidor (SSE), porque o navegador mantém só seis desses abertos para um mesmo
endereço: com mais páginas que isso no OBS, as outras esperariam para sempre. Um `GET /overlays/events`
simples ainda responde com eventos enviados pelo servidor, para ferramentas.

## O que uma página pode fazer

Uma página lê sem permissão nenhuma o que já está na tela de qualquer forma (espectadores, anúncios,
tópicos, as próprias configurações). Todo o resto está listado nas `permissions` dela (**Página e
permissões**, ou o `overlay_save` do MCP), e uma página de outro overlay, ou que o Streamerz não serviu, é
recusada:

| Permissão | Deixa as páginas |
| --- | --- |
| `chat.read` | Ler o chat dos seus canais |
| `alerts.read` | Ver seguidores, inscrições, presentes, doações e raids |
| `chat.send` | Enviar mensagens no chat como você |
| `actions.run` | Executar as ações conectadas a ele |
| `values.write` | Guardar valores próprios |
| `voice.speak` | Falar texto em voz alta com as vozes deste computador (`streamerz.speak`) |

## Arquivos

Os arquivos de um overlay ficam na pasta `groups` ao lado do `streamerz.json`, não dentro dele. Um nome pode
ter pastas (`img/wheel.png`), então uma página aponta para seus estilos, scripts, imagens, sons e vídeos com
endereços relativos. Arquivos grandes são enviados em pedaços e dá para pular dentro de um vídeo.

## Imagens

Uma página pode usar as imagens com que o Streamerz é desenhado, em `/overlays/-/...`:

| Endereço | É |
| --- | --- |
| `brands/<name>.svg` | o logo de uma plataforma ou app: `twitch`, `youtube`, `kick`, `tiktok`, `spotify`... |
| `badges/<platform>-<role>.svg` | um selo de chat para o qual a plataforma não dá imagem |
| `emotes/tiktok/<name>.png` | um smiley do chat do TikTok (`[laughcry]`, `[heart]`...), que o TikTok manda como palavra |
| `icons/<name>.svg` | um ícone do [Lucide](https://lucide.dev) em branco; `icons/<rrggbb>/<name>.svg` naquela cor |
| `cover` | a capa da música, onde o player a entrega como imagem (Windows) |
| `fonts.css`, `fonts/<name>.woff2` | as fontes que vêm com o Streamerz. Toda página já as tem: escreva o nome em `font-family` |
| `guide` | este guia, como página |
| `streamerz.d.ts` | os tipos de `window.streamerz`, para um editor (um overlay novo ganha uma cópia na pasta) |

## Estilo

Um overlay deve parecer que alguém o fez para este streamer. O que faz um parecer gerado é sempre a mesma
coisa: a fonte do sistema, caixas escuras arredondadas com borda fina e desfoque, um degradê de roxo para
azul, um brilho, versaletes com espaçamento largo, um ícone em cada canto. Tire isso primeiro. Depois:

- **Comece por uma coisa, não por uma cor.** Um cartão-postal, um ingresso de cinema, uma fita cassete, uma
  placa de loja, uma ficha de receita, uma página de quadrinhos. A contagem é um carimbo ou uma vela, o nome
  é uma etiqueta de bagagem, um alerta é uma carta que vira.
- **A letra carrega o estilo.** Uma fonte com personalidade para títulos, uma legível para o chat, uma
  manuscrita no máximo para nomes. 32 vêm com o Streamerz, pelo nome, sem nada para instalar (o
  `overlay_look` as lista dizendo como é cada uma); o `overlay_art` traz qualquer outra do Google Fonts para
  os arquivos do overlay.
- **Use imagens de verdade.** Estampas antigas, gravuras, fotos de papel, madeira e tecido. O `overlay_art`
  procura as que estão em domínio público ou CC0, recorta um desenho do papel e escreve o `CREDITS.txt`.
  Nunca use uma cuja licença você não conhece, e nunca carregue uma da internet durante a live.
- **Poucas cores, sempre as mesmas.** Duas do streamer (Meu visual), a tinta e o papel do estilo. Uma
  configuração segue o Meu visual com `"look"` na declaração: `name`, `socials`, `main`, `second`,
  `display`, `text` ou `hand`.
- **Seja irregular.** Gire um cartão um grau, deixe uma flor passar por cima da moldura, corte o papel
  torto. Nem tudo centralizado, nem tudo do mesmo tamanho.
- **Deixe se mexer como a coisa se mexeria.** Papel cai e assenta, uma carta vira, pixels andam em passos,
  tinta aparece aos poucos. Quando nada acontece, nada se mexe além do fundo.
- **Deixe o jogo em paz.** Sobre um jogo: a câmera, um nome e alertas que passam. As listas de nomes são para
  as cenas em que o streamer fala.
- **Dê para ler de longe.** Chat com 24 px ou mais (40 px numa tela vertical), contraste de 4,5:1, nada em
  cima do rosto.

```json
{"name": "main", "label": "Main colour", "kind": "color", "default": "#f2674f", "look": "main"}
```

## Tópicos

| Tópico | Valor |
| --- | --- |
| `viewers` | `{twitch, youtube, kick, tiktok, total}`. Uma plataforma que não está conectada é `null`. As contagens são lidas uma vez por minuto enquanto uma página escuta. |
| `ad` | Enquanto a Twitch toca um anúncio: `{running: true, duration, endsAt, isAutomatic, startedAt}`; quando termina, `{running: false}`. `endsAt` é em milissegundos. |
| `song` | A música do app do Spotify neste computador (veja `streamerz.song`), ou `{playing: false}` quando ele está fechado. |
| qualquer nome | Definido pela subação **Overlay** (tópico e valor), por uma página (`streamerz.publish`) ou pela ferramenta MCP `overlay_publish`. |

Para mostrar o placar de um jogo ou uma meta, faça uma ação que roda no gatilho certo e termina com uma
subação Overlay. Para fazer uma página agir uma vez (começar uma enquete, girar uma roleta), defina um tópico
por uma ação e deixe a página agir quando ele muda: os exemplos Poll e Prize wheel fazem isso a partir de um
comando do chat.

## Para assistentes (MCP)

Um assistente cria, testa e compartilha um overlay sem janela nenhuma:

1. `overlay_examples` lista os exemplos (cada um é um bom ponto de partida); com `add` instala um, e
   `overlay_read` com `file` entrega o texto de qualquer arquivo dele.
2. `overlay_save` cria um overlay ou muda um numa só chamada: os arquivos como texto (`files`) ou base64
   (`filesBase64`), as `settings`, `values`, `permissions`, `pages`, `test`, e `connect` para dar a ele
   um grupo de ações. A resposta traz os endereços das páginas e `checks`, o que corrigir antes de compartilhar.
3. `overlay_shot` abre uma página num navegador deste computador sem janela, manda a ela rodadas `test` de
   dados inventados e entrega um PNG com o que o console disse e os erros do script (com a linha do
   arquivo); a imagem também volta na resposta como imagem. `obs_stage_shot` desenha a cena do OBS em que o
   overlay vai ficar, só a partir do layout (uma silhueta para a câmera, padrões de teste para as capturas,
   os overlays de verdade no lugar), e `obs_layout` dá a mesma cena em números.
   `overlay_test` manda dados inventados (ou exatamente os eventos e tópicos dados) para as páginas
   já abertas; `overlay_inspect` diz o que as páginas abertas escutam, receberam e registraram.
   `overlay_draft` muda configurações sem salvar: só as páginas abertas como prévia (`?preview=1`)
   mostram o rascunho, até ele ser salvo (em toda página, no OBS também) ou desfeito.
   `overlay_look` lê e define o Meu visual; `overlay_art` acha imagens e fontes livres e as põe num overlay
   (veja "Estilo").
4. `overlay_add_to_obs` cria a fonte de navegador no OBS; `overlay_connect` conecta um grupo de ações
   (ou o desconecta); `overlay_rename` renomeia um overlay (e o grupo conectado); `overlay_delete` exclui um arquivo ou o overlay inteiro.
5. As ações são criadas com `describe`, `new_action` e `save` (o `group` delas é o nome do overlay) e
   testadas com `fire_trigger` e `inject_chat`.
6. `template_check`, `template_export`, `template_inspect` e `template_import` o compartilham como um
   arquivo `.streamerz`. `overlay_publish` define um tópico.

O mesmo é a requisição WebSocket `StreamerzOverlay` com um `op` (`list`, `read`, `save`, `rename`,
`delete`, `test`, `inspect`, `obs`, `connect`, `disconnect`, `examples`, `add_example`, `shot`). A página
Overlays é `core_view` e `core_action` com o domínio `overlays`, e seus formulários são os tipos de
`entity_form` `overlay:new`, `overlay:import`, `overlay:rename:<row>`, `overlay:settings:<row>`,
`overlay:page:<row>`, `overlay:connect:<row>` e `overlay:export:<row>`.

### Montar um visual completo (cenas, overlays e alertas)

Um pedido como "começando em breve, só conversando, jogos, reacts, encerrando e já volto, na horizontal e
na vertical, ligadas, com alertas e uma moldura de câmera" é um trabalho só, feito nesta ordem:

1. `stream_studio` com `refresh: true`: anote as cenas que já existem, se há uma tela vertical e o nome
   da entrada da câmera.
2. Comece por um tema: `overlay_examples` os lista (os exemplos `theme-`), cada um um visual completo com
   uma página por elemento nos dois tamanhos (`background`, `starting`, `brb`, `ending`, `frame`, `labels`,
   `alerts`, `chat`, e o mesmo com `-vertical`) e um `scenes.json` dizendo quais páginas cada cena
   tem. Adicione o mais próximo com `add`, ajuste as configurações (nome do streamer, redes, cores,
   minutos da contagem) com `overlay_save` e mude os arquivos ali quando o visual pedido for diferente.
   Um visual sem tema parecido é escrito do mesmo jeito: uma página por elemento e o próprio `scenes.json`.
   Leia "Estilo" primeiro, e ache as imagens e fontes com `overlay_art` antes de escrever qualquer CSS.
3. Se o `setup_overview` mostrar o servidor HTTP desligado, ligue-o com `core_action` (domínio
   `integrations`, ação `http.enable`): o OBS carrega as páginas dele.
4. `stream_action` `studio.build` com `value: {overlay, camera}` cria cada cena do plano na tela
   principal e a gêmea `Vertical` na tela vertical, liga cada par, põe as páginas de baixo para cima
   (uma página usada em várias cenas é uma única fonte do OBS, compartilhada) e encaixa a entrada de câmera
   citada em `camera` onde o `@camera` do plano manda. Ele é pedido uma vez. Execute de novo depois de uma
   mudança: ele só acrescenta o que falta. A resposta lista o que foi feito e o que falhou. Um plano também
   pode ser passado direto como `scenes` (`[{name, layers, vertical, verticalName, camera, verticalCamera}]`,
   retângulos em pixels de uma tela de 1920x1080 ou 1080x1920).
5. `overlay_shot` em cada página com dados de teste, `obs_stage_shot` nas duas telas, `overlay_test` nos
   alertas. Corrija o que estiver estranho antes de terminar.
6. Termine com as cenas, fontes e páginas de overlay criadas, pelo nome, e como conferi-las.

Mudanças avulsas usam `scene.create` (com `name` e `canvasId`), `scene.link` (`itemId` a cena
principal, `canvasId` a tela vertical, `verticalId` a cena vertical) e `layer.create`
(`kind: "overlay"` com `group` e `file`, ou `kind: "existing"` com `sourceId` para compartilhar uma).

Fundos aleatórios que nunca podem repetir: tire a semente de `crypto.getRandomValues` ao carregar e siga
sorteando novos valores aleatórios enquanto roda (sem loop fixo, sem clipe gravado). Desenhe num `<canvas>`
a uma taxa de quadros modesta (cerca de 20 fps) para o OBS continuar leve.

## Verificações de desenvolvimento

`node dev/test-overlays.mjs` confere uma instância de desenvolvimento descartável com porta WebSocket 8095 e
porta HTTP 7495. Precisa de Node com suporte nativo a WebSocket e do Chromium. Ele cria grupos de teste e
uma ação, então use uma configuração de desenvolvimento isolada. Confere tópicos e eventos ao vivo, totais de
espectadores, o fim de anúncios, configurações, exportação e importação de grupos, HTML local e origens
estrangeiras recusadas. As capturas de tela vão para `/tmp/szoverlay`.

`node dev/test-examples.mjs` adiciona todos os exemplos ao mesmo tipo de instância, abre cada um no
Chromium, alimenta-o com o Testar e um chat inventado, experimenta as configurações e os comandos e confere
que mais de seis páginas abertas ao mesmo tempo continuam todas ao vivo. Com o app do Spotify rodando, ele
também confere a música de verdade.

Nomes de eventos antigos como `ObsStudio.SceneChanged`, `Inputs.KeyPress`, `Inputs.MouseClick`, `Twitch.FirstWords`, `StreamerbotRemote.*`, `Misc.ClipboardChanged` e `Webhook.CustomWebhook` ainda funcionam, nas inscrições e em `streamerz.event`; o evento chega com o nome atual (`Obs.SceneChanged`).

## Camadas reutilizáveis do Studio

Em **Overlays**, abra **Exemplos**, adicione **Camadas de estúdio** (o overlay se chama Studio layers) e escolha **Configurações**.
Defina **Camera name** com o seu canal e **Style** como **League** (moldura dourada entalhada, veludo e moedas
de ouro) ou **Minecraft** (troncos, flores e placas penduradas).
Use **Adicionar ao OBS** em cada página e depois mova e redimensione-as separadamente.
Cada fonte escuta só os eventos que desenha. **Clear chat overlay** remove as mensagens
deste overlay. **Skip alert** avança a fila dele. Nenhum dos dois modera um canal.

| Página | Tamanho no navegador | Posição |
| --- | --- | --- |
| `chat.html` | 520x352 | Alinhe a borda de baixo acima do HUD. Cabem três mensagens. |
| `alerts.html` | 720x160 | Centralize acima da ação. Na vertical, ponha abaixo da placa da câmera. |
| `frame.html` | 480x336 | Ponha sobre uma câmera de 480x278, com as bordas de baixo juntas. A moldura cobre as bordas da câmera. Na vertical, use 1080x680 sobre uma câmera de 1080x608 com o nome embaixo, bordas de cima juntas. |
| `index.html` | 1920x1080 ou 1080x1920 | Layout completo opcional para uma fonte só. Deixe de fora quando usar as camadas separadas. |

Use **Fonte existente** na segunda cena para compartilhar o mesmo sinal, a fila e o estilo.
Cada item de cena tem sua própria transformação. Se a mesma página precisar de dois estilos ou de tamanhos
de navegador diferentes, crie duas fontes de navegador e nomeie-as pela função, como
`(Minecraft) Chat` e `(League) Chat`. Mudar uma URL compartilhada muda todos os usos daquela entrada.

Uma URL pode fixar o estilo de uma fonte enquanto as outras seguem as Configurações. Acrescente
`?style=Minecraft` ou `?style=League`. Se o endereço já tiver um ponto de interrogação,
mantenha a marca e acrescente `&style=Minecraft`. Na moldura da câmera, use `plate=top`
ou `plate=bottom`. Por exemplo, use
`http://127.0.0.1:7474/overlays/Studio%20layers/frame.html?style=League&plate=bottom`
com o servidor local padrão. Os nomes de estilo antigos, Rift e Overworld, também funcionam.
Um estilo não reconhecido segue as Configurações. Os arquivos do exemplo ficam em `assets/examples/studio/files/`.

### Conferir uma composição com o MCP

1. Leia `stream_studio` e `obs_layout` primeiro. Anote a tela de destino, a cena, as dimensões
   e as entradas já reaproveitadas. Confira o que está no ar, inclusive cenas ligadas. Pergunte qual
   informação do jogo deve continuar visível, onde vai a câmera e se o mapa deve ser escondido.
2. Prefira uma fonte por elemento que se mexe, muda de estilo ou se esconde por conta própria.
   Use `layer.create` com `kind: "existing"` para uma entrada compartilhada. Mantenha a câmera e o
   gameplay separados. Para um HUD isolado, use `cutout.begin`, revise o recorte, a máscara
   e o destino com `cutout.plan` e então aplique o plano aprovado a um clone.
   Um clone acompanha o gameplay. Um filtro no original muda todos os usos dele.
3. Comece pela entrada mais parecida do `overlay_examples`. Leia as configurações atuais com
   `overlay_read` antes de mudá-las. Ao acrescentar um estilo, estenda as opções do
   `choice` existente, mantenha o padrão salvo e preserve as configurações sem relação.
   Use `overlay_draft` para uma prévia. Mantenha a mesma paleta e escala de texto entre
   as páginas, com uma superfície contrastante atrás do texto. Deixe espaço livre em volta
   do rosto, do HUD, das legendas e do centro da ação.
4. Confira o `overlay_shot` com estado vazio e com dados de teste. Olhe o tamanho pequeno
   de exibição além da resolução cheia. Experimente um nome longo, várias linhas de chat,
   uma rajada de alertas, uma mensagem apagada e um alerta pulado. Limpar ou pular
   afeta todas as páginas do grupo, então use um grupo de teste separado para os ensaios.
5. Compare os dois layouts com `obs_stage_shot` sobre fundos claros, escuros e carregados.
   Confira sobreposições e cortes com os contornos ligados, depois a legibilidade com eles desligados.
   O palco usa substitutos para vídeo privado. Confirme a câmera de verdade, as máscaras e as
   bordas dos filtros na prévia local do OBS antes de usar a cena no ar. Não troque
   o programa para inspecionar uma cena.

Para ensaiar fora do ar, chame `overlay_test` com
`{"overlay":"Studio layers","topics":{"studio.sample":"raid"}}`.
Todas as páginas abertas deste grupo recebem o teste. A página de chat mostra três linhas
temporárias de espectadores inventados. A página de alerta mostra a raid.
Experimente `follow`, `sub`, `gift`, `cheer` ou `donation` para outro alerta. Uma publicação
comum de tópico não dispara a amostra.

### Referência do layout completo

As coordenadas são esquerda, topo, largura e altura em pixels da tela. Os retângulos de HUD
se referem a uma entrada de gameplay de 1920x1080. Ajuste-os à escala de HUD do jogo.
Por exemplo, o modo criativo pode omitir corações e armadura. Confira o jogo antes de
escolher uma área. A câmera cobre o minimapa no layout horizontal do League.

| Cena | Câmera | Recorte do HUD | Destino do HUD |
| --- | --- | --- | --- |
| League horizontal | 1440, 802, 480, 278 | Nenhum | HUD original |
| Minecraft horizontal | 28, 800, 432, 248 | Nenhum | HUD original |
| League vertical | 0, 0, 1080, 540 | 531, 920, 584, 160 | 0, 1624, 1080, 296 |
| Minecraft vertical | 0, 0, 1080, 540 | 589, 874, 742, 206 | 0, 1620, 1080, 300 |

No layout vertical completo, comece o gameplay em y=620 e preencha o espaço até
o HUD. Mantenha a fonte de navegador acima da câmera, do gameplay e dos clones do HUD.
