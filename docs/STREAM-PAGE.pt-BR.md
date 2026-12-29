# Página Transmissão: o que cada plataforma permite

Um estudo da página Transmissão (`src/core/stream.rs`), plataforma por plataforma: o que a plataforma deixa um app
ler e mudar, o quão atual pode ser e quanto custa, o que a página fazia antes da 1.9.0 e o que mudou.
As respostas das plataformas abaixo foram lidas em 2026-11-15 nos canais da própria pessoa dona (todos fora do ar) com
`platform_api` (MCP) e `dev/stream-check.mjs`; o que precisa de uma live está marcado como "verificar ao vivo".

## O que estava errado (antes da 1.9.0)

- Nenhum cartão dizia se a plataforma estava ao vivo, desde quando ou quantas pessoas assistiam.
- Fora do ar, a linha de anúncios da Twitch dizia "Pronto. 0 adiamentos restantes." (a Twitch mantém a programação em zero nesse caso), e
  Passar anúncio, Adiar, Marcar momento e Criar clipe ficavam todos habilitados: cada um falha fora do ar. O Passar
  anúncio do YouTube e da Kick também ficava habilitado fora do ar.
- A página só atualizava quando outra coisa a redesenhava, e perguntava de novo no máximo a cada 30 segundos.
  Um título ou categoria mudado no painel da Twitch ou da Kick não aparecia até lá, embora as duas
  plataformas já enviem essa mudança ao Streamerz (EventSub `channel.update`, Pusher `LivestreamUpdated`).
- As plataformas eram lidas uma depois da outra, e uma mudança em várias plataformas rodava uma depois da outra.
- O título do YouTube vinha de baixar a página de exibição inteira (cerca de 1 MB de HTML) a cada leitura. A
  descrição e as tags nunca eram lidas de volta ("custa cota": uma leitura custa 1 unidade de 10.000 por dia), então
  o formulário começava vazio e a categoria e a privacidade não apareciam. A transmissão pronta no canal de teste
  era **privada**, e nada na página dizia isso.
- As tags da Kick eram lidas de um campo que a resposta de canal da Kick não tem (`custom_tags` fica na live).
  O estado de anúncios da Kick respondia 401 (um login de antes da permissão de anúncios) e a página escondia isso sem avisar.
- O cartão do TikTok dizia "o TikTok não compartilha o título", mas a consulta de sala que o chat faz o traz.
- Salvar o formulário de todas as plataformas enviava de novo cada valor preenchido para todas as plataformas, inclusive o
  `videos.update` de 50 unidades do YouTube, mesmo quando nada mudava lá.

## Twitch (Helix e EventSub)

| | Como | Custo, atualidade |
|---|---|---|
| Título, categoria, tags, idioma, classificações de conteúdo, conteúdo de marca, atraso | `GET channels` | Um pedido; enviado pelo EventSub `channel.update` (título, categoria, idioma, classificações) |
| Ao vivo, início, espectadores, miniatura | `GET streams` (vazio fora do ar) | Um pedido; `stream.online`/`offline` enviados; espectadores consultados (sem envio) |
| Anúncios: próximo, último, duração, adiamentos, tempo sem pre-roll | `GET channels/ads` (`channel:read:ads`) | Só o dono (afiliados e parceiros); `channel.ad_break.begin` enviado na hora; tudo zero fora do ar |
| Seguidores, inscritos, metas, hype train | `channels/followers`, `subscriptions`, `goals` | Não ficam nesta página (Chat e overlays) |
| Mudar | Um `PATCH channels` (título, jogo, tags, idioma, atraso, classificações, conteúdo de marca), anúncio, adiamento, marcador, clipe | Só o dono; anúncios, adiamento, marcador e clipe precisam de uma live |

Limites: título de 140 caracteres, 10 tags de até 25 letras e dígitos, atraso de 0 a 900 segundos (parceiros). 800 pedidos por minuto.

## Kick (API oficial e Pusher)

| | Como | Custo, atualidade |
|---|---|---|
| Título, categoria, ao vivo, início, espectadores, marcação de adulto, idioma | `GET /channels` (o objeto `stream`) | Título e categoria voltam **vazios fora do ar** (visto); enviados pelo Pusher `LivestreamUpdated`, `StreamerIsLive`, `StopStreamBroadcast` |
| Tags | `GET /livestreams?broadcaster_user_id=` (`custom_tags`) | Só ao vivo (verificar ao vivo) |
| Fora do ar: a última live (título, categoria, tags, início) | `GET kick.com/api/v2/channels/{slug}/videos`, público, sem login | No máximo a cada 10 minutos por canal. Uma mudança feita aqui fora do ar aparece como a da próxima live até uma começar |
| Anúncios | `GET /ads/ad-break-status` (`ads:read`) | Um login de antes da 1.x não tem o escopo: 401; `opted_in: false` desativa os controles de anúncio |
| Busca de categoria | `GET public/v2/categories?name=`, com reserva `GET /categories?q=` | Resolve o ID da categoria antes de um `PATCH /channels` em lote |
| Mudar | Um `PATCH /channels` (título, ID da categoria, tags personalizadas), `POST /ads/ad-break` (7 a 90 s) | Só o dono |

Os webhooks da Kick (`livestream.status.updated`, `livestream.metadata.updated`) precisam de um endereço HTTPS
público, que um app de desktop não tem; o Pusher cobre o mesmo.

## YouTube (Data API v3)

10.000 unidades por dia por projeto. Uma listagem custa 1 unidade, `videos.update` e `thumbnails.set` custam 50.

| | Como | Custo |
|---|---|---|
| A transmissão ao vivo, em teste ou a próxima; estado, privacidade, início agendado, latência, DVR, início e parada automáticos | `liveBroadcasts.list part=snippet,status,contentDetails mine=true` | 1 |
| Título, descrição, tags, categoria, privacidade, conteúdo para crianças, espectadores, curtidas | `videos.list part=snippet,status,liveStreamingDetails,statistics` | 1 |
| Saúde da transmissão (boa, razoável, ruim, sem dados), problemas e resolução e taxa de quadros na CDN | `liveStreams.list part=status,cdn` na transmissão vinculada | 1, durante `live`, `liveStarting`, `testing` e `testStarting` |
| Mudar título, descrição, tags, categoria, privacidade | `videos.update` (com o ID da transmissão em cache) | 50 |
| Miniatura | `thumbnails.set` (com o ID da transmissão em cache) | 50 |
| Criar ou agendar | `liveBroadcasts.insert` | Ação explícita |
| Vincular uma chave de codificador existente | `liveStreams.list` para chaves reutilizáveis, depois `liveBroadcasts.bind` na transmissão escolhida | As listas usam só o nome da chave e o ID do recurso |
| Entrar ao vivo | Confere a transmissão escolhida e a transmissão vinculada, depois `liveBroadcasts.transition` quando há sinal | Ação explícita |
| Latência, DVR, início e parada automáticos | Lidos de `contentDetails` | Mostrados no cartão; `liveBroadcasts.update` continua separado |
| Anúncio | `liveBroadcasts.cuepoint` (com o ID da transmissão em cache) | Canais monetizados, ao vivo |

Não há envio pela plataforma: o leitor do chat percebe quando uma live começa e termina. O tempo de espera do YouTube (`300s`,
mais `30s` de espera ao abrir) só é registrado em uma leitura bem-sucedida, então erros passageiros são tentados de novo na próxima visita,
e o `broadcast_id` em cache evita consultas extras em atualizações, miniaturas e cuepoints. O canal de outra
pessoa não tem acesso pela API: o título e os espectadores vêm da página de exibição, como antes. Fora do ar,
a próxima live dele (agendada), senão a última, vem da playlist de lives do canal (`UULV` e o
ID depois de `UC`): `playlistItems.list` e `videos.list`, 2 unidades.

Criar transmissão funciona em um canal com live habilitada, conectado pelo Google. Ela começa com visibilidade
Privada e exige a escolha do público. Deixe o horário de início vazio para prepará-la agora, ou informe uma
data e hora locais para agendar. O início automático vem desligado. Encerrar quando o codificador parar vem ligado.
Conecte o OBS ou outro codificador com a chave de transmissão do YouTube vinculada, comece a enviar vídeo e então clique em
Entrar ao vivo. Se o canal não tiver uma chave reutilizável, use o Studio para configurá-la primeiro. Veja o [ciclo de vida de
uma transmissão do YouTube](https://developers.google.com/youtube/data/live/life-of-a-broadcast).

As permissões de canal do YouTube Studio deixam um gerente ou editor convidado administrar transmissões no Studio.
A API de transmissões usa o canal autorizado pelo OAuth. O Google só documenta agir em nome de
outro canal para parceiros do YouTube CMS elegíveis. A página Transmissão tem um link para o YouTube Studio
para administrar transmissões delegadas.
[Permissões de canal do YouTube](https://support.google.com/youtube/answer/9481328?co=GENIE.Platform%3DDesktop&hl=en),
[API de criação de transmissão](https://developers.google.com/youtube/data/reference/rest/v3/liveBroadcasts/insert).

## TikTok (sem API pública)

| | Como | Observações |
|---|---|---|
| Título, início, espectadores, estado de pausa, curtidas, moedas de presentes | `api-live/user/room` (a consulta de sala do chat), contadores de eventos da live | O estado de pausa atualiza na hora com `streamPaused`/`streamResumed` |
| Fora do ar: título e início da última live | A mesma consulta de sala, sem login: uma sala encerrada mantém o título | No máximo a cada 10 minutos por canal |
| Mudar o título | Extensão do navegador, `webcast/room/update_room`, como a conta logada ali | Fora do ar ele é salvo para a próxima live (`tiktok.nextTitle`) e definido quando ela começa (tentado 6 vezes, com 10 s de intervalo, enquanto a extensão se prepara) |

Categoria e tags não têm API nenhuma.

## OBS Studio (estado das saídas sem custo)

As instâncias do OBS já conectadas são consultadas com `GetStreamStatus` quando a página Transmissão atualiza (sem
conexões extras nem temporizadores em segundo plano) e acordadas por `StreamStateChanged` / `Disconnected`. O resumo
mostra em espera, transmitindo, quadros perdidos, avisos de congestionamento, reconectando ou parado enquanto uma plataforma
está ao vivo.

Quando o OBS começa ou para uma transmissão, conecta, ou uma saída de multistream começa ou para, o Streamerz lê
para quais plataformas as saídas enviam (a mesma detecção da página Transmissão). Enquanto o OBS transmite para o
TikTok ou o YouTube e a live daquela plataforma ainda não foi encontrada, o chat dela é verificado a cada 10 s (a cada
20 s depois de 3 minutos) até conectar, em vez dos 90 s (TikTok) ou 30 s (YouTube) habituais. O YouTube
também consulta a API pela sua transmissão a cada minuto em vez de a cada 5. As verificações não gravam nada no
registro; depois de 3 minutos, um aviso diz que a live ainda não apareceu, uma vez por transmissão.

## O que mudou na 1.9.0

- Cada cartão diz Ao vivo (desde quando, quantos assistem: a contagem do chat, senão a da plataforma), Testando
  (verificação de recebimento antes da live no YouTube), Pausada (TikTok), Fora do ar, ou por que não consegue mudar nada. As contagens
  de espectadores são consultadas enquanto a página Transmissão está aberta, como no Chat.
- Anúncios, adiamento, marcador e clipe ficam desligados com "Verificando contas e a live..." antes de a primeira leitura
  terminar, "Só ao vivo." quando a plataforma está fora do ar, e com o motivo de o canal não ser elegível quando na Twitch
  ele não é afiliado nem parceiro ou na Kick tem `opted_in: false`. A linha de anúncios mostra o tempo sem pre-roll, o horário
  e a duração do último anúncio e o estado imediato do EventSub `channel.ad_break.begin`.
- O `channel.update` da Twitch (inclusive idioma e classificações de conteúdo) e o `LivestreamUpdated` da Kick atualizam o
  cartão na hora, sem pedido; o começo ou o fim de uma live e a pausa e retomada do TikTok também. A Twitch e a
  Kick são lidas a cada minuto com a página aberta, o YouTube a cada 5 minutos (com uma espera de 30 segundos ao reabrir
  a aba; registrada só quando dá certo), a menos que Recarregar seja apertado, algo mude, ou uma live comece ou termine.
- As plataformas são lidas em paralelo, e mudanças de metadados, categoria e tags da Twitch e da Kick vão em um único
  `PATCH` por plataforma em vez de três chamadas em sequência.
- O YouTube é lido pela Data API (2 unidades fora do ar, 3 em teste ou ao vivo) em vez da página de
  exibição: título, descrição, tags, categoria, privacidade, início agendado, conteúdo para crianças, latência, DVR,
  início e parada automáticos, curtidas, espectadores, saúde da transmissão e formato de vídeo na CDN. O `broadcast_id` em cache é
  reaproveitado em `videos.update`, `thumbnails.set` e `liveBroadcasts.cuepoint`.
- A Kick lê as tags da live, mostra os dados de público adulto e idioma, e diz quando o login não tem a permissão de
  anúncios.
- O TikTok mostra título, início, estado de pausa, curtidas e moedas da live a partir do estado de sala e de live já acompanhado.
- A saúde da saída das conexões do OBS (`GetStreamStatus`) é resumida quando o OBS já está conectado.
- Um valor que a plataforma já mostra não é enviado de novo; um formulário que não muda nada diz isso.

## Testes

- Testes unitários leem respostas reais (recortadas) de cada plataforma, conferem as travas de primeira leitura e de fora do ar,
  as atualizações em lote da Twitch e da Kick, os ganchos de EventSub/Kick/TikTok/OBS, o ritmo de cota e o cache do ID de transmissão do
  YouTube, e que valores iguais não são enviados (`core::stream::tests`).
- `platform_api` (MCP, modo de desenvolvimento) e o pedido `StreamerzPlatformApi` fazem uma chamada bruta à plataforma
  usando o próprio login do Streamerz, para um teste ver o que a plataforma diz sem copiar um token.
- `node dev/stream-check.mjs` lê a página e cada plataforma diretamente (só GETs) e falha onde
  discordam: título, categoria, tags, estado ao vivo ou em teste, atraso e privacidade do YouTube. Rode com as
  plataformas conectadas em uma instância de desenvolvimento, fora do ar e de novo ao vivo.

## Editores ampliados

A pessoa dona aprovou os campos adicionais aceitos. O editor do cartão da Twitch oferece idioma, atraso de transmissão
de parceiro (0 a 900 segundos, mostrado para parceiros ou quando diferente de zero), conteúdo de marca e as seis classificações
de conteúdo que o Helix pode mudar. A Twitch atribui MatureGame pela categoria; essa classificação é lida (e mostrada no
resumo do cartão), mas nunca enviada em uma mudança. Só as classificações alteradas são ligadas ou desligadas. O editor do
YouTube e o formulário combinado oferecem categoria e privacidade. Essas mudanças usam um único `videos.update` junto com
título, descrição e tags. Os campos graváveis atuais de snippet e status são preservados; campos somente leitura
são excluídos. Mudar para público ou não listado apaga um agendamento de publicação, o que é explicado no
campo de privacidade. Salvar sem mudanças continua não enviando nada. A página nomeia as plataformas ao vivo, soma contagens de espectadores só quando todas as plataformas ao vivo têm uma, mostra o estado de transmissão
do OBS conectado e oferece Contas ao lado do aviso de permissão de anúncios da Kick.

Fontes conferidas para esses acréscimos em 2026-11-15:
[atualizações de canal da Twitch](https://dev.twitch.tv/docs/api/reference/channels),
[classificações de conteúdo da Twitch](https://dev.twitch.tv/docs/api/reference/ccls),
[atualizações de vídeo do YouTube](https://developers.google.com/youtube/v3/docs/videos/update).

## Aceitação ao vivo

O teste ao vivo foi adiado a pedido da pessoa dona. A implementação e os testes com dados de exemplo não contam como
aceitação ao vivo. A pessoa dona vai preencher a lista de verificação de plataformas em [UNTESTED.md](UNTESTED.md) depois de testar.
As tags da Kick ao vivo, o título da sala, a pausa e a escrita de título do TikTok, a saúde de transmissão em teste e ao vivo do YouTube e
as ações que só funcionam ao vivo continuam sem verificação em uma transmissão real.

## Redesenho da 1.14.0

A Transmissão diz primeiro quais plataformas estão ao vivo. Os cartões mostram título, categoria, tags e detalhes da plataforma,
depois as ações daquele canal. Ferramentas fora do ar explicam quando ficam disponíveis. Contas
desconectadas dividem uma única seção de configuração. O editor combinado e o formulário de anúncio aparecem quando têm um destino.

Os acréscimos a seguir são um projeto para o núcleo e o MCP. Ainda não foram implementados. Os exemplos
mostram acréscimos propostos à visão `stream`. O núcleo fornece o texto traduzido, a elegibilidade, os destinos
e os resultados. A janela desenha o mesmo retrato que o MCP lê. Use as seções, o Health, os campos de
formulário, os avisos e os diálogos de confirmação que já existem. Mantenha o resumo e a ação principal acima dos cartões. Em
620 px, empilhe a ação abaixo do resumo, use uma coluna, quebre as linhas de botões e coloque cada resultado sob a
etapa dele. Na largura total, use dois cartões por linha e coloque resultados curtos ao lado das etapas. Mantenha os motivos longos
visíveis. Use as funções de data compartilhadas para horários agendados.

### Entrar ao vivo em tudo e encerrar tudo

Um controle principal abre uma revisão. Mostre Go live everywhere quando todos os destinos escolhidos estiverem parados.
Mostre End everywhere quando algum estiver ativo, inclusive um codificador ainda rodando. Em um início parcial, ofereça também
Retry failed no resultado. Se o estado for incerto, ofereça Review streams e confira de novo
antes de escolher uma direção. O primeiro clique nunca inicia um codificador nem encerra uma transmissão.

```json
{
  "everywhere": {
    "button": {"id":"everywhere.review","label":"Go live everywhere","icon":"radio","primary":true},
    "operation":"start","reviewId":"r7","phase":"review",
    "confirm":{"id":"everywhere.confirm","label":"Start selected streams","enabled":true},
    "cancel":{"id":"everywhere.cancel","label":"Cancel"},
    "targets":[
      {"platform":"youtube","channelId":"ch1","channel":"Studio A","selected":true,"state":"ready",
       "broadcastId":"video1","title":"Sunday show","privacy":"unlisted",
       "steps":[
         {"id":"input","label":"Check the linked stream key","state":"done"},
         {"id":"encode","label":"Start OBS Main","connectionId":"obs1","outputId":"out1","vertical":false,"state":"ready"},
         {"id":"video","label":"Wait for YouTube to receive video","state":"pending"},
         {"id":"publish","label":"Go live on YouTube","state":"pending"}
       ]},
      {"platform":"tiktok","channelId":"ch2","channel":"Studio A","selected":false,"state":"blocked",
       "steps":[{"id":"portrait","label":"Start vertical output","connectionId":"obs1","outputId":"out2",
                 "vertical":true,"state":"blocked","reason":"This output needs manual control in OBS."}]}
    ]
  }
}
```

- Descubra saídas por `outputs.rs` nas instâncias do OBS já conectadas. Aplique as preferências, inclua
  telas verticais e agrupe por destino. Mostre explicitamente saídas ignoradas, sem destino, ambíguas e
  manuais. Nunca omita em silêncio um destino obrigatório. Bloqueie a confirmação até cada destino escolhido
  estar pronto ou ser excluído explicitamente pela pessoa. Explique saídas compartilhadas e una as escolhas delas.
- Use `StreamerzCoreAction` no domínio `stream` para revisar, confirmar, cancelar e tentar de novo. Confirmar recebe
  `reviewId` e os IDs dos destinos escolhidos (use plataforma mais ID do canal, não um nome de exibição). Confira de novo
  conexão, IDs de saída, canal, transmissão, privacidade e vínculo contra aquele retrato. Exija uma nova
  revisão quando algo mudar. Por exemplo, envie
  `{"request":"StreamerzCoreAction","domain":"stream","action":"everywhere.confirm","reviewId":"r7","selected":[{"platform":"youtube","channelId":"ch1"}]}`.
  Confirmar de novo devolve a mesma operação. Cancelar antes da confirmação
  descarta a revisão. Fechar o andamento nunca implica cancelar.
- Inicie cada saída escolhida e inativa uma vez por conexão com `change_required`. Respeite a ordem da saída
  principal. No YouTube, confira o vínculo combinado antes de iniciar o OBS. Espere o sinal chegar,
  depois use a transição protegida que já existe ou observe o início automático. Avise antes de iniciar qualquer saída
  que possa publicar sozinha. A revisão de encerramento lista os títulos ao vivo afetados, as saídas compartilhadas e a parada automática.
  Conclua a transmissão do YouTube escolhida explicitamente quando necessário e pare as saídas escolhidas, conferindo
  a parada automática à parte. Pule etapas já atendidas. Nunca pare saídas sem relação em caso de falha.
- Atualize a visão existente por eventos e por atualização explícita. Só a confirmação de recebimento deixa uma etapa pendente.
  Separe a atividade do codificador do estado confirmado pela plataforma. Limite as esperas e então mostre não confirmado, com
  Check again. Mantenha visíveis as linhas que deram certo depois de uma falha parcial. Tente de novo só as etapas não resolvidas, depois de
  conferir o estado real. Sem consulta em segundo plano nem conexão nova enquanto parado.

```json
{
  "everywhere": {
    "operation":"stop","phase":"partial","reviewId":"r8",
    "button":{"id":"everywhere.review","label":"End everywhere","icon":"square"},
    "targets":[{"platform":"youtube","channelId":"ch1","state":"unconfirmed",
      "steps":[{"id":"encode","state":"done","result":"OBS stopped sending video."},
               {"id":"finish","state":"unconfirmed","result":"YouTube has not confirmed the end.",
                "action":{"id":"everywhere.check","label":"Check again"}}]}],
    "retry":{"id":"everywhere.retry","label":"Retry failed"}
  }
}
```

### Configuração de live do YouTube

Mantenha uma configuração de live editável por canal autorizado. Ofereça Use last live para capturar a última
transmissão concluída e os metadados do vídeo dela em uma prévia. Salvar substitui o modelo daquele canal
só depois da revisão. Nunca sobrescreva edições ao atualizar. Sem uma live anterior, ofereça uma configuração vazia com
Privado escolhido e exija uma escolha explícita de público. Mantenha Criar transmissão para eventos avulsos.

```json
{
  "liveSetup": {
    "channelId":"ch1","revision":4,"sourceBroadcastId":"previous",
    "title":"Sunday show","description":"Weekly recap","categoryId":"20","tags":["games"],
    "privacy":"private","madeForKids":false,"latency":"low","dvr":true,
    "autoStart":false,"autoStop":true,"thumbnail":{"assetId":"cover1","name":"Cover.png"},
    "playlistId":"list1","streamId":"input1",
    "streamOptions":[{"id":"input1","label":"Main encoder"}],
    "playlistOptions":[{"id":"list1","label":"Weekly shows"}],
    "studioTasks":{"gameTitle":true,"dualFormat":true,"verticalKey":true},
    "buttons":[
      {"id":"setup.capture","label":"Use last live"},
      {"form":"stream_youtube_setup","id":"setup.edit","label":"Edit live setup"},
      {"id":"setup.prepare","label":"Prepare next live","primary":true}
    ]
  }
}
```

Use campos de formulário para todos os valores salvos. Resolva entradas reutilizáveis pelo ID do recurso e mostre só os
nomes. Nunca envie nem guarde valores brutos de chave. Peça uma miniatura, playlist, público ou chave que faltem
em vez de adivinhar. Valide combinações de campos e a propriedade antes de criar. Mostre a visibilidade
e o início automático ao lado de Prepare next live, principalmente quando um codificador já está enviando vídeo.

Prepare next live cria uma transmissão futura, aplica os metadados do vídeo, vincula a entrada reutilizável
escolhida, envia a miniatura salva e adiciona o vídeo à playlist escolhida. Omita etapas opcionais
sem valor. Reaproveite as verificações de criação e vínculo que existem. Persista o ID da nova transmissão assim que a
criação der certo. Retome esse rascunho depois de uma falha ou reinício. Quando o resultado da criação for incerto,
concilie as transmissões futuras antes de criar outra. Mostre um rascunho existente com Open ou Resume,
e exija uma escolha explícita para criar outro. A preparação nunca inicia o OBS nem pede a transição
para ao vivo. Bloqueie a preparação se o início automático puder publicar na hora em uma entrada ativa.

```json
{
  "preparedLive": {
    "broadcastId":"video1","channelId":"ch1","revision":4,"state":"needsStudio",
    "title":"Sunday show","privacy":"private","scheduledAt":null,
    "steps":[{"id":"create","state":"done"},{"id":"metadata","state":"done"},
             {"id":"bind","state":"done"},{"id":"thumbnail","state":"done"},{"id":"playlist","state":"done"}],
    "studio":{"title":"Finish in YouTube Studio",
      "button":{"id":"setup.studio","label":"Open YouTube Studio","icon":"external-link"},
      "url":"https://studio.youtube.com/video/video1/livestreaming",
      "tasks":[{"id":"gameTitle","label":"Choose the game title","checked":false},
               {"id":"dualFormat","label":"Enable dual format","checked":false},
               {"id":"verticalKey","label":"Choose the vertical stream key","checked":false}]}
  }
}
```

A API pública define a categoria, mas não consegue escolher o título do jogo, ativar o formato duplo nem escolher a
chave vertical. Lembre as tarefas pedidas no modelo. Zere as marcações delas a cada nova transmissão.
Abra o Studio naquela transmissão. Registre a conclusão manual por transmissão com `setup.studio_done` e
mostre como confirmada pela pessoa. Mantenha tarefas não concluídas na revisão de início. Só uma saída vertical do OBS
não confirma o formato duplo do YouTube. Exponha capturar, salvar, preparar, tentar de novo e as ações do Studio pelos
mesmos formulários e ações do núcleo que a janela usa, delimitados por canal, revisão e ID de transmissão.

### Título da próxima live do TikTok

Fora do ar, separe o título da última live do título editável da próxima live. Leia o `tiktok.nextTitle`
existente e use o formulário de título existente. Exija uma conta de navegador correspondente. Ao vivo,
mostre o título atual e a ação Editar normal. Separe salvo, aplicando, aplicado e falhou.
Mantenha o título pretendido em caso de falha, mostre o motivo e ofereça tentar de novo. Use as tentativas
e o evento de início da live que a extensão já tem. Salvar fora do ar não pode abrir um navegador nem iniciar uma live.

```json
{
  "nextLiveTitle": {
    "label":"Next live title","value":"Friday Q&A","state":"saved",
    "help":"The browser extension applies this title when your next live starts.",
    "button":{"id":"tiktok.edit","form":"stream_info.tiktok","label":"Edit","enabled":true},
    "reason":null,"result":null
  }
}
```

Os dados de aceitação devem cobrir estados de saída misturados, revisões antigas, confirmação duplicada, configuração vertical
manual, chaves reutilizáveis ausentes, um vínculo que falhou e é retomado sem uma segunda criação, canais trocados,
um salvamento do TikTok fora do ar e uma falha da extensão. Confira cada um em 620 px e na largura total nos dois idiomas.
