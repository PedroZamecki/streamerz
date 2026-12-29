# Usar o Streamerz pelo MCP

Registre o executável do Streamerz com o argumento `--mcp` na configuração de MCP do seu cliente, ou use a
página MCP do app. Defina `STREAMERZ_URL` com o endereço WebSocket da instância em execução quando precisar.
Instâncias de desenvolvimento normalmente usam `ws://127.0.0.1:8090/`; o padrão distribuído é a porta 8080.
O processo MCP em si não abre janela e só se conecta quando uma ferramenta precisa do app em execução.

Chame `guide` sem um nome para listar os guias do usuário e o índice da referência. `CHAT` abre o guia
rápido e `docs/CHAT` abre o guia detalhado. Use `reference/README` para o índice da referência.

## Configuração rápida e ferramentas de alto nível

Comece com `setup_overview` para ver contas, OBS Studio, música, doações e a prontidão dos overlays numa
única chamada somente de leitura, e execute `doctor` depois de mudanças para conferir que está tudo bem.
Para automações comuns, prefira as ferramentas de alto nível a montar JSON cru de ações à mão:
`create_chat_command`, `create_simple_automation`, `patch_entity` e `configure_obs_quickstart`. O servidor
MCP também anuncia prompts iniciais (`prompts/list`) e recursos de guia e estado somente de leitura
(`resources/list`), e Início rápido -> Configurar com IA pode instalar, se você quiser, a skill de
configuração do Streamerz que vem junto, para os assistentes compatíveis.

## Criar e testar uma ação

1. Chame `list_templates` primeiro. Um modelo pode já cobrir a tarefa.
2. Ache os tipos com `list_triggers` e `list_subactions`, depois chame `describe` para ver os campos,
   `formState` (`form`, `no_settings` ou `json`), a situação `available` e um item pronto. `docs` dá
   exemplos e requisitos; `docs_search` acha páginas da referência por palavras.
3. Chame `new_action`, preencha os triggers e subActions e teste com `run_scenario` ou
   `preview_gift_trigger`. Chame `guide` com o nome `scenarios` para ver o formato de cenário. Essas
   ferramentas funcionam sem app em execução nem conta.
4. Use `save` para instalar a ação. Use `get` antes de editar um item existente: `save` substitui o item
   inteiro com o mesmo id. Guarde o id salvo que ele devolve.
5. Numa instância de desenvolvimento, use `fire_trigger` ou `inject_chat` para testar a configuração
   instalada, e `action_history` para ver o resultado de cada passo. A saída de chat deles é capturada.
   Eles esperam um pouco pelas ações; trabalho atrasado pode terminar depois. `chat_out` entrega as
   mensagens capturadas que sobraram.

## Inspecionar e mudar uma instância em execução

`get` lê ações, comandos, temporizadores, grupos de usuários, filas, globais, observadores e
acompanhadores de arquivo, clientes e servidores WebSocket e conexões do OBS Studio e do Streamlabs
Desktop. Para uma global, pegue o ID da linha em `core_view globals`. `get`, `entity_form` e
`entity_draft` mascaram credenciais. Ao salvar um item existente, deixar um segredo mascarado ou omiti-lo
mantém o valor guardado. `action_history` devolve as execuções recentes de ações com o `executionStatus`
observado. Os grupos de ações têm ferramentas próprias para membros, metadados, variáveis, ícones,
arquivos e exportação. `export_actions` e `export_group` devolvem um objeto de exportação e um texto de
importação. Passe o objeto para `import_actions`. Importações que contêm programas exigem revisão antes de
definir `allowPrograms`. Um grupo inteiro, com páginas e arquivos, é compartilhado como um arquivo
`.streamerz`: `template_check`, `template_export`, `template_inspect` e `template_import`
(veja `docs/OVERLAYS.md`).

`connectors` informa se o OBS e o Spotify estão disponíveis, sem segredos. As ferramentas do Spotify exigem
uma integração ativada e com login feito, menos `spotify_local`, que lê uma sessão de mídia do Windows. Os
pedidos ao OBS e os controles de reprodução e fila do Spotify agem em aplicativos de verdade, inclusive no
modo de desenvolvimento. Integrações desativadas continuam desligadas.

Use `core_status` para a saúde atual das conexões no modo normal. `core_view` mostra os modelos da janela,
incluindo `accounts`, `stream_apps`, `servers` e `spotify`. Para mudar um canal lido, use `search_channels`
e então chame `core_action` no domínio `accounts` com `<platform>.set_channel`, passando o identificador
como `itemId`. Use `<platform>.own_channel` para o canal da conta conectada. A ação `<platform>.channel`
devolve o modelo do localizador de canais. A Twitch também aceita `twitch.more_permissions`. Confira
`prompts` para ver os passos pendentes do usuário. Você pode cancelar a espera do login por dispositivo da
Twitch com `answer_prompt`. O código de dispositivo aparece na janela.

O cartão da conta Streamerz usa o mesmo domínio `accounts`. Use `cloud.login` para abrir a aprovação no
navegador, `cloud.status` para retomar ou renovar uma sessão e `cloud.logout` para sair. `cloud.backup`
pergunta antes de enviar as preferências do desktop. `cloud.snapshots` e `cloud.packs` carregam as linhas
cujos botões usam `cloud.restore:<id>` e `cloud.install:<id>`. Essas operações pedem confirmação. Links de
aprovação no navegador, códigos de pareamento e credenciais nunca entram nas respostas do MCP.

Dois caminhos sem conta funcionam do mesmo jeito. No domínio `backups`, `folder.backup` e `folder.restore`
gravam e leem preferências portáteis numa pasta que o usuário escolhe (`folder.change` escolhe outra). No
domínio `overlays`, `cloud.free_packs` lista os pacotes grátis servidos como arquivos estáticos assinados e
instala o escolhido depois de conferir a assinatura. Todos perguntam antes por `prompts`.

`connection` com `action: "refresh"` lê o estado da conexão do OBS Studio ou do Streamlabs Desktop. Omita
`itemId` para ler todas as conexões daquele tipo. Conectar e desconectar exigem uma conexão existente.

`sounds` lista o que o Streamerz está tocando agora, com o `positionMs` e o `durationMs` de cada som, as
saídas e o volume principal. Ele pode pausar, retomar ou baixar sons pelo nome. `sound_play` devolve
`soundId` e `durationMs`. `sound_stop` para a reprodução. Essas ferramentas usam os alto-falantes de
verdade deste computador e não disparam nenhum gatilho (veja `docs/SOUNDS.md`). A página Sons (Tocando,
Biblioteca, Painel, Vozes, Buscar vozes, Saída) é `core_view` e `core_action` com o domínio `sounds`.
`speak` diz um texto com uma voz instalada do sistema, neural ou personalizada, na vez dela entre as outras
falas, e para, limpa, pausa ou desliga a fala. `voices` lista as vozes instaladas, o catálogo neural
embutido, as vozes personalizadas e o estado do motor neural (e aceita `unload`, `sample`, `cancel` e
`record_mic`); `voice_install` e `voice_remove` instalam ou apagam o motor neural ou um modelo de voz
(pergunte ao usuário antes de baixar); `voice_mix` cria misturas de vozes Kokoro, clones de voz do Pocket
TTS (com `consent: true`) e vozes com efeito (eco, rádio, robô). Veja `docs/VOICES.md`.

A página própria de um overlay é `core_view overlays` com `view: {"overlay": "<group>:<file>", "overlayTab":
"settings|test|media|live|alerts|code"}`; seus formulários e botões passam por `entity_form`, `edit_entity`
e `core_action`, como os da janela. `overlay_draft` lê e muda as configurações não salvas do editor,
`overlay_control` lê e define os controles ao vivo de um overlay (e dá o endereço da doca deles), e a aba
Alertas de uma caixa de alertas é a aba `alerts` dessa visão.

`agents` descobre clientes. `agent_setup` muda a configuração do cliente escolhido; pergunte ao usuário
antes de mudar outro programa. O estado do `tiktok_bridge` é somente leitura. Retry atualiza o login e o
estado de envio da extensão conectada. Login pede ao navegador pareado que entre no TikTok. Instalar e
remover mexem no navegador do usuário. `tiktok_gifts` lê o catálogo de presentes descoberto na sala do
TikTok conectada (e o atualiza pela conta do navegador quando `refresh: true` é passado).

## Módulos e complementos

`modules` lista as plataformas, os apps de live e os serviços, dizendo se cada um está ligado, conectado e
usado por uma ação; com `module` e `on`, liga ou desliga um. Desligar um que está em uso pergunta antes ao
usuário na janela. `addons` lista as partes com lançamento próprio (a extensão do navegador, o módulo do
OBS), procura versões novas e as instala. `cancel` para um download. Colocar arquivos no OBS sempre
pergunta ao usuário. A página Complementos é o domínio `addons` do `core_view`, com as vozes também.

## Desenvolvimento e falhas

Inicie o app com `STREAMERZ_DEV=1` para usar `status`, `log`, `fire_trigger`, `inject_chat`, `chat_out`,
`ui`, `obs_request` e `platform_api`. Os testes de cenário offline e de prévia do filtro de presentes não
precisam da variável de desenvolvimento. Uma instância normal não expõe esses pedidos de desenvolvimento.

`platform_api` faz uma chamada à Twitch Helix, à Kick ou à YouTube Data API pelo cliente em execução e seu
login, e devolve a resposta como a plataforma a deu. Use para comparar o que uma página mostra com o que a
plataforma diz (o `dev/stream-check.mjs` da página Transmissão faz isso) sem copiar um token. Um GET só lê,
mas uma leitura no YouTube custa 1 unidade da cota diária do canal; qualquer outro método muda o canal de
verdade.

A ponte MCP não autentica sessões WebSocket. Use uma instância de desenvolvimento local separada com a
autenticação desligada. Um serviço indisponível ou um argumento errado devolve `isError: true` com o
motivo. Um cenário que falhou devolve `passed: false` e as falhas. Os argumentos das ferramentas são
conferidos antes de os pedidos chegarem ao app. A maioria dos pedidos espera 10 segundos pela resposta. A
busca de canais espera 60 segundos. Saídas do OBS, login no TikTok e atualização de presentes esperam 50
segundos. Importação ou inspeção de modelos, subações, pedidos ao OBS e `obs_layout` esperam 35 segundos;
`obs_stage_shot` espera 75 segundos mais a própria espera. Depois de um tempo esgotado, uma conexão caída
ou um desafio de autenticação, a próxima chamada reconecta. Uma mudança que esgotou o tempo pode ter sido
concluída. Leia o estado dela antes de tentar de novo.

Execute `python3 dev/mcp_smoke.py target/debug/Streamerz` para exercitar todas as ferramentas anunciadas por
stdio numa instância de desenvolvimento separada em `DISPLAY=:99`. Ele usa configurações descartáveis e
nenhuma credencial de conta. Os caminhos de sucesso com OBS, Spotify e plataformas ao vivo ainda precisam
de um serviço configurado. Execute `cargo test mcp::tests` para as regressões de esquema, despacho e
protocolo.

## Imagens

As ferramentas que fazem uma imagem a entregam na resposta como conteúdo de imagem do MCP (`type: "image"`,
base64), depois do texto JSON, para um assistente que não abre arquivos também a ver. O JSON mantém o
`path` do arquivo em tamanho real. `overlay_shot` e `obs_stage_shot` reduzem a imagem no navegador para
1280 pixels no lado maior, em PNG (um JPEG com qualidade 80 quando o PNG passaria de uns 2 MB e o fundo não
é transparente); `inline: false` a deixa de fora. O `ui shot PATH` de desenvolvimento entrega o PNG quando
o arquivo tem menos de 2 MB. O Streamerz não tem código de imagem próprio para isso: quem reduz é o
navegador sem janela.

## Layout do OBS e imagens do palco

`obs_layout({scene?, filters?, connectionId?})` lê uma cena do OBS conectado (padrão: a cena do programa)
sem nenhuma imagem: o tamanho da tela e da saída, fps, os nomes das cenas, a cena do programa e a da
prévia, e todos os itens, o de baixo primeiro. Um item tem `id`, `name`, o `kind` do OBS, `category`,
`private`, `visible`, `locked`, `blend`, o `sourceWidth` e o `sourceHeight` nativos, a transformação como o
OBS a dá e o que o Streamerz calcula a partir dela: `frame` (a caixa antes da rotação, o ponto de giro,
a rotação e os espelhamentos), `corners` depois da rotação, `content` (onde a fonte recortada fica dentro
dos limites) e `crop`. Os filtros vêm como `{name, kind, enabled}` (`filters: false` os pula). Grupos e
cenas dentro da cena listam os próprios `items` (quatro níveis no máximo, uma cena dentro de si mesma uma
vez).

Categorias: `camera`, `game`, `screen`, `window`, `media`, `image`, `text`, `browser`, `overlay` (uma
página de overlay do Streamerz, com o nome do `overlay` e o arquivo), `color`, `scene`, `group`, `audio` e
`other`. Um tipo que o Streamerz não conhece é `other` e privado. Só as fontes de navegador e de cor têm as
configurações lidas: as de uma captura, câmera, mídia ou imagem (títulos de janela, nomes de dispositivos,
caminhos de arquivo) nunca são, e uma fonte de navegador de outro site mantém só o `host`.

`obs_stage_shot({scene?, pattern?, outline?, test?, waitMs?, path?, inline?, connectionId?})` desenha a
cena só a partir desse layout, no tamanho da tela, no mesmo navegador sem janela que o `overlay_shot` usa,
e entrega um PNG. Câmeras são um cartão cinza com a silhueta de cabeça e ombros; capturas de jogo, tela e
janela e tipos desconhecidos, um padrão de teste com rótulo (`pattern`: `busy` barras coloridas sobre um
xadrez, `dark` ou `bright` para o pior caso atrás de texto claro ou escuro); mídias e imagens, uma caixa
hachurada; fontes de navegador de outros sites, uma caixa com o host; fontes de cor, a cor delas; texto,
uma barra clara. Os overlays do Streamerz são as páginas de verdade, no lugar, e `test` manda a elas
rodadas de dados inventados antes da imagem. `outline: true` desenha a caixa e o nome de cada item por
cima. A resposta lista os overlays desenhados e o que está só `approximated` (filtros ativos, modos de
mesclagem).

Nenhuma das duas ferramentas pede imagem ao OBS: nenhum `GetSourceScreenshot` ou `SaveSourceScreenshot` é
enviado, e testes provam isso contra um OBS falso. O `obs_request` de desenvolvimento recusa os dois, e o
`ui shot` de desenvolvimento desenha a prévia do editor de overlay sem a foto da cena do OBS. Os pedidos do
protocolo são `StreamerzObsLayout` e `StreamerzObsStage`, com os mesmos campos; eles funcionam fora do modo
de desenvolvimento.

## Saídas de transmissão do OBS

`obs_outputs({connectionId?})` descobre os destinos de transmissão num OBS já conectado. Com várias
conexões, passe `connectionId`. A resposta tem `outputs`, `canvases` e `capabilities`. Uma saída tem um
`id` opaco, `source`, `name`, `active` e `reconnecting` que podem ser nulos, `controllable`, `platform` e
`platformSource` opcionais e alguma `limitation`. Uma plataforma `name_hint` é um palpite pelo nome, não um
destino verificado. Gravações e câmeras virtuais ficam de fora.

`obs_outputs_control({connectionId?, op: "start" | "stop", outputs: [id, ...]})` age exatamente nesses IDs.
Ele redescobre primeiro, rejeita seleções que faltam ou são ambíguas antes de mudar qualquer coisa e
devolve um resultado por destino. `requested` significa que o plugin enfileirou o comando, não que o
destino está ao vivo. Leia `obs_outputs` de novo para ver o estado real. `unchanged` significa que ele já
estava no estado pedido. Uma transmissão principal selecionada é iniciada e confirmada primeiro, e parada
por último. Se ela está reconectando, o Streamerz espera a reconexão existente em vez de mandar outro
pedido de início. Se o início dela falha, os inícios adicionais são pulados. Uma transmissão principal que
não foi selecionada nunca é iniciada sem você pedir.

O pedido do protocolo é `StreamerzOutputs`, com `op: "list" | "start" | "stop"`, `connectionId` e
`outputs`. Ele usa a autenticação normal da conexão e funciona fora do modo de desenvolvimento. A
descoberta não ativa uma integração, não abre outro socket, não lê arquivos de configuração de plugins nem
mantém uma tarefa consultando. Só há tempos limite para pedidos em andamento e para a espera do evento de
início de uma transmissão principal selecionada.

Adaptadores compatíveis:

- OBS padrão: a transmissão principal e o serviço dela; enumeração de telas quando o obs-websocket permite.
- Aitum Stream Suite: saídas de transmissão configuradas, estado real e as telas dele.
- Aitum Multistream: saídas horizontais e verticais configuradas; o estado é lido das saídas em execução
  correspondentes e dos eventos confirmados de início e parada. O plugin descarta a saída quando ela para,
  então uma que o OBS não lista está parada, a não ser que uma saída ao vivo sem dono possa ser ela. As que
  estão ao vivo são paradas pelo próprio OBS, não pelo botão do plugin. O estado vindo de eventos é
  descartado ao desconectar e ao trocar de coleção de perfil ou cenas. Os nomes precisam ser únicos,
  inclusive entre telas.
- Aitum Vertical: o grupo de transmissão da primeira tela que corresponde. Iniciá-lo inicia todos os
  destinos ativados naquela tela. A API dele não lista um a um os destinos parados.
  Esse controle agregado é omitido quando o Multistream já lista os destinos verticais dele.
- Fork websocket do Multi-RTMP (`sorayuki.multi_rtmp`): destinos por ID. O plugin original, sem essa API de
  fornecedor, não lista pelo obs-websocket os destinos configurados e parados.
- Outros plugins: saídas de serviço instanciadas que o OBS expõe. Possíveis saídas duplicadas ao lado de um
  plugin compatível são somente leitura; use o controle do destino no plugin.

As APIs de plugins não expõem de forma consistente os metadados de plataforma, servidor ou codificador.
O Streamerz informa essa lacuna em vez de inferir uma plataforma confirmada ou iniciar uma transmissão
principal não selecionada. Adaptadores de saída do Streamlabs Desktop não fazem parte destas ferramentas
do OBS.

Referências do protocolo: [obs-websocket](https://github.com/obsproject/obs-websocket/blob/master/docs/generated/protocol.md),
[Aitum Stream Suite](https://github.com/Aitum/obs-aitum-stream-suite/blob/main/src/utils/obs-websocket.cpp),
[Aitum Multistream](https://github.com/Aitum/obs-aitum-multistream/blob/main/multistream.cpp),
[Aitum Vertical](https://github.com/Aitum/obs-vertical-canvas/blob/master/vertical-canvas.cpp),
[fork websocket do Multi-RTMP](https://github.com/davidcool/obs-multi-rtmp-websocket-support/tree/pr-obs-websocket).

Os formulários do cartão da Transmissão (`stream_info.twitch` e `stream_info.youtube`) expõem as opções de
cada plataforma por `entity_form` e `edit_entity`. A categoria e a privacidade do YouTube também aparecem em
`stream_info`. Use os índices dos campos e as escolhas que o formulário devolve. Os rótulos de conteúdo da
Twitch são booleanos; campos omitidos mantêm os valores atuais. O comando `form KIND` do `ui` de
desenvolvimento abre um formulário real do núcleo na página de seções atual, permitindo conferir layouts
offline sem conectar uma conta.

## Stream Studio, Overlay Studio e contexto do assistente (1.16.0)

- `catalog`: pesquisa páginas, ações, comandos, conexões, overlays e ferramentas rápidas (o mesmo índice
  da paleta de comandos do `Ctrl+K`).
- `recipes`: trabalhos prontos com os passos (um visual completo, alertas, uma caixa de chat, um comando,
  pedidos de música, uma conferência antes de entrar ao vivo...). Sem argumentos, lista todos; com `id`,
  entrega um com os passos. Quando um combina com o pedido, siga-o. Veja [ASK-AI.md](ASK-AI.pt-BR.md).
- `ai_services`: os serviços de IA que a etapa Ask AI pode usar, com a chave do próprio streamer ou neste computador: liste-os
  com os limites e o que já usaram, adicione, mude, teste ou exclua um. Uma chave nunca é lida nem definida aqui: o streamer a
  digita em **IA e MCP**, **Serviços de IA**.
- `ai_context`: devolve o resumo da página e do app, sem dados sensíveis, preparado para o
  [Perguntar à IA](ASK-AI.pt-BR.md). Segredos, credenciais, caminhos de arquivo e capturas do OBS ficam de fora
  por projeto.
- `stream_studio`: lê o estado do OBS Studio conectado para o Stream Studio (telas horizontal e Aitum
  Vertical, cenas, camadas, mixer de áudio, destinos de multistream, verificações do Diagnóstico de Plugins
  e estado do assistente de recorte) sem capturar quadros do OBS.
- `obs_lighter`: `check` (o que pode deixar o OBS mais leve: páginas de overlay que nada muda viram um filme
  em loop ou uma imagem, e configurações que custam à toa), `list`, `apply` e `undo` com `ids`, `again` (um
  filme cujo overlay mudou desde então) e `stop`. `check` não muda nada no OBS. Um filme pode ter um
  `sound`. Recusado enquanto o OBS está ao vivo ou gravando. A receita `lighter` tem os passos.
- `obs_transitions`: `list` (as transições, a que está em uso, o tempo dela e o de cada cena), `use`,
  `duration`, `scene` (a de uma cena), `set` (configurações de uma), `remove`, `preview` e `stinger`. Um
  stinger vem de um estilo com cores, palavras, uma imagem e um som, ou de uma página sua em `html`.
  `preview` responde com os quadros dele como imagem e `coveredAtCut`, e não precisa do OBS. `set`,
  `remove` e `stinger` precisam do módulo do Streamerz para adicionar ou remover uma transição; sem ele, o
  arquivo do stinger é criado e um stinger existente passa a usá-lo. Com uma tela vertical, `list` tem
  `vertical`, e todos estes a mantêm em sincronia enquanto `follows` for verdadeiro (o `stream_action`
  `studio.preview` com `verticalTransitions` falso separa as duas); `canvas` `vertical` é só para ela. A
  receita `transitions` tem os passos.
- `stream_action`: executa mudanças validadas do Stream Studio (troca de cena, visibilidade, trava e ordem
  de camadas, mudo e volume de áudio, início e parada de saídas, passos do assistente de recorte) com
  tokens `requestId` idempotentes. Leia `stream_studio` primeiro. Use o connectionId, a generation e a
  revision dele. Inspecione o canvasId e o sceneId de destino antes de escrever. `scene.create` inspeciona
  uma cena nova naquela tela. `scene.inspect` recebe o itemId e o canvasId da cena, deixando a outra tela e
  as duas saídas quietas. Reaproveite uma entrada com `layer.create` e kind `existing`, depois recorte a
  cópia com `layer.transform` usando op `patch` e cropLeft, cropTop, cropRight e cropBottom em pixels da
  fonte. `layer.create` aceita as opções de `studio.create`. Para `filter.create`, passe o ID da camada como
  itemId e inclua name e um ID de predefinição de `studio.filterPresets` em value. Atualize antes de
  alternar `filter.enabled` com o ID do filtro novo. Um filtro de fonte afeta todas as cenas que
  compartilham aquela fonte. `layer.edit` atualiza o conteúdo da fonte conforme o kind. `layer.rename`
  renomeia a entrada compartilhada. `layer.duplicate` adiciona um item que aponta para aquela entrada.
  `scene.rename` recebe um nome novo. Pergunte antes de usar `confirm: true` em `layer.remove`,
  `scene.remove` ou `filter.remove`. Remover o último item pode remover a entrada. Filtros recebem um
  sourceId e um itemId de filtro. `scene.link` recebe o itemId de uma cena principal, o canvasId vertical e
  o verticalId. Passe null em verticalId para desligar. As ligações acompanham as mudanças do programa
  enquanto conectado, mesmo com a Transmissão fechada. Com o módulo e o Aitum Vertical, o OBS guarda a
  ligação e troca por conta própria. Sem eles, o Streamerz a guarda por UUID. Para transferir um par local,
  confira `studio.module.adopt` e use `scene.link` com aquele par e `adopt: true`. Um conflito mantém o par
  local.
- Inspecione `studio.module` para a configuração e os recursos carregados. Use `doctor.module` para conferir
  o disco, mesmo offline. Depois do consentimento, `doctor.install` abre uma revisão privada na janela do
  Streamerz. Deixe a reinicialização do OBS para o usuário quando as saídas estiverem paradas. Verifique com
  `doctor.check` ao reconectar.
- Para um HUD ao vivo, inspecione a cena que contém a fonte mestre para obter o tamanho. Chame
  `cutout.begin` com sourceId, canvasId e sceneId. Use o draftId como itemId e a revision dele em
  `cutout.update` com changes.regionPreset igual a `champion`, `abilities` ou `hotbar`. Ajuste a região à
  escala real do HUD. Confira o carrier, a máscara, os avisos e o estado ao vivo de `cutout.plan`. Só
  depois da revisão, use a revision e o planId devolvidos em `cutout.apply`. Guarde o receiptId para
  desfazer. O Source Clone e o Advanced Masks deixam o usuário ajustar uma cópia ao vivo no OBS.
- `studio.profile` em `stream_action` mede as fontes e filtros do OBS quando pedido. Veja
  [o módulo do Streamerz para o OBS](OBS-MODULE.pt-BR.md) para a instalação e os limites de medição.
- `overlay_add_to_obs` aceita connectionId, o nome da cena e o canvasUuid vertical quando se aplica. Um
  destino explícito que falta falha. Omitir todos os campos de destino mira a cena do programa. Para fontes
  independentes de chat, alertas e moldura, instale o exemplo `studio` e selecione uma página e o estilo
  declarado dela em `layer.create`. Reaproveite cada entrada entre layouts quando o conteúdo for o mesmo.
  Confira nomes longos, alertas sobrepostos, folga do rosto, contraste e visibilidade do HUD nos dois
  tamanhos. Uma prévia esquemática sozinha não diz se um elemento real do jogo está coberto.
- `overlay_look`: o Meu visual, o nome do streamer, redes, cores e fontes que todo overlay segue, e as
  fontes que vêm com o Streamerz.
- `overlay_art`: procura imagens livres (domínio público e CC0, do Openverse e do Cleveland Museum of Art,
  numa única imagem numerada), põe uma num overlay, recortada do papel se pedido, e traz qualquer fonte do
  Google Fonts, com os créditos.
- `overlay_palette`: extrai as cores de marca dominantes de uma imagem ou devolve as razões de contraste
  WCAG 2.2 e as paletas prontas embutidas.
- `overlay_generate`: cria um overlay novo a partir de um dos 8 modelos embutidos (16:9 ou 9:16) com as
  cores e configurações escolhidas.
- `overlay_duplicate`: clona um overlay existente (inclusive rascunhos de código não salvos) com um nome
  novo.
- `overlay_history`: lista, mostra ou restaura pontos de verificação limitados de cada overlay (até 10 por
  overlay, dentro de um limite de memória compartilhado de 4 MiB para desfazer e refazer).
- `overlay_frames`: renderiza uma folha de contato com quadros do overlay ao longo do tempo no Chromium sem
  janela para conferir animações, texto que transborda e erros de execução.
- `kick_follows` acrescenta `test_relay` e `forget_relay_secret` para o Retransmissor em VPS própria, e o
  `core_action` no domínio `integrations` expõe `streamlabs.test_alert`, `streamlabs.test_result`,
  `streamlabs.recent_activity` e `streamelements.loyalty_lookup`.

## Acompanhar o chat e responder

`wait_for` (pedido `StreamerzWait`) dorme até algo acontecer, então um assistente nunca precisa perguntar de novo e de
novo. Responde assim que há algo, ou vazio com `timedOut` depois de `seconds` (50 por padrão, 55 no máximo). Chame em
sequência com o `cursor` da última resposta: o que foi dito no meio também vem, uma vez.

```json
{"words": ["botty"], "questions": true, "mentions": true, "gather": 8, "most": 20, "cursor": "..."}
```

Os filtros rodam no Streamerz, então o que eles deixam de fora não gasta tokens. `platforms`, `roles`, `users` e
`skipUsers` precisam todos concordar. De `words` (palavras inteiras), `questions` e `mentions` (das contas do streamer)
basta um. Comandos e o que foi enviado pelo Streamerz ficam de fora, a não ser que `skipCommands` ou `skipOwn` seja falso.
`gather` espera mais alguns segundos depois do primeiro, para responder várias pessoas de uma vez, e `least` espera por
essa quantidade. `others` conta o que ficou de fora.

Responda com `chat`: `{"op": "send", "platform": "twitch", "msgId": "...", "text": "..."}` responde àquela mensagem.

`events` espera por qualquer outra coisa, como `Subscribe` recebe: `{"Obs": ["SceneChanged"], "Twitch": ["Raid"]}`. Um nome
errado é recusado. A primeira chamada começa a ouvir e nada se perde por 10 minutos depois da última. `missed` conta o
que não coube mais (500 ficam guardados) e `restarted` diz que um cursor era velho demais. O prompt `answer-chat` tem o
trabalho inteiro.

Para o chat ser respondido sem nenhum assistente aberto, use um modelo: veja [Perguntar a uma IA](ASK-AI.pt-BR.md).

## Menos ferramentas para um modelo pequeno

A descrição de cada ferramenta é lida pelo modelo a cada pergunta, cerca de 25.000 tokens por todas. Muitos clientes só
carregam quando precisam. Para um que não faz isso, inicie o servidor com `--mcp --few-tools`: doze ferramentas,
`find_tools`, que acha as outras pelo que você quer fazer, e `use_tool`, que as chama. São cerca de 4.000 tokens.

Cada ferramenta diz se só olha (`readOnlyHint`) e se apaga (`destructiveHint`).

## Chat flutuante

Chame `floating_chat` (pedido `StreamerzFloatingChat`) sem argumentos para ler as configurações.
`window` é nulo enquanto está fechada ou abrindo. Depois de pronta, informa o backend e as telas
disponíveis. As operações `show`, `hide`, `lock`, `unlock` e `center` não recebem outros argumentos.
`shot` devolve só a superfície do chat como PNG transparente, inclusive travada.
Ele nunca lê a área de trabalho. Por exemplo, para colocar o chat na primeira tela, envie
`{"op":"move","settings":{"screen":"","x":24,"y":80,"width":360,"height":420}}`.

`set` e `move` aceitam um objeto `settings` parcial. Uma mudança rejeitada deixa as configurações antigas
intactas.

| Chaves | Valores |
| --- | --- |
| enabled, locked, newestFirst, events, badges, avatars, timestamps | booleanos |
| twitch, youtube, kick, tiktok, hideCommands, hideBots | booleanos |
| hidden | nomes separados por vírgula |
| screen, x, y | nome da tela e distâncias a partir do canto superior esquerdo. As duas em 65535 centralizam a janela |
| width, height | 160 a 1600 e 80 a 1600 |
| opacity, textSize, seconds | 0 a 100, 10 a 40 e 1 a 300 |
| look | default, compact, bubble, columns, stacked, cards, retro, desk, terminal ou outline |
| links | booleano, cartões para links de sites conhecidos |
| design | o que muda no estilo, veja abaixo |
| keyCode, modifierMask | os mesmos códigos de Atalhos. A tecla é 120 (F9) se não for definida. Zero desliga o atalho de travar |
| content, url, overlay, text | o que uma janela sua mostra (chat, eventos, texto, web ou overlay), e qual |
| transparent, onlyMessages, channelChat, muted | booleanos para uma página: sem fundo, só as mensagens de um chat conhecido enquanto travada, o chat do endereço de um canal, sem som |
| zoom, reloadSeconds, css, script | 25 a 400, 0 a 86400 (0 é nunca), sua própria aparência e código para uma página |
| excludeCapture | booleano, disponível quando `canExcludeCapture` é verdadeiro no Windows |

A operação `look` mostra e destrava a janela e abre as ferramentas de estilo dela. Para mudar o estilo sem elas, use
estas. `options` responde cada chave de um estilo com seus valores, os estilos, as plataformas, os cargos e os eventos, e
`fonts` as fontes deste computador. Leia `options` primeiro: está sempre certo para a versão que está rodando.

| Operação | O que faz |
| --- | --- |
| style | muda só o que `settings` diz (`look`, `design`, `textSize`, `opacity`...). `null` tira uma mudança. Outro `look` começa dele mesmo |
| undo, redo | um passo para trás ou para a frente, até 30, também os feitos à mão |
| reset | o estilo como ele é, sem as mudanças |
| copyLook | pega o estilo da janela em `from` |
| test | envia linhas inventadas só para esta janela: `count` (1 a 50) diferentes, ou as suas em `lines`, uma a cada `every` milissegundos. A resposta diz quais ela mostra e qual filtro esconde as outras |
| shot | uma imagem, para ver como ficou |

Uma linha de `test` tem qualquer um de `user`, `platform`, `text`, `role`, `color`, `reply`, `badges`, `kind` (message,
follow, gift, sub, raid...) e `args` para os valores de um evento: `{"op":"test","lines":[{"user":"Ana",
"platform":"kick","text":"oi","role":"moderator"},{"kind":"gift","platform":"tiktok"}]}`. Nenhum chat e nenhuma ação
ficam sabendo.

`design` tem só as mudanças: `{}` é o estilo como ele é. Para nomes à direita em 30% da largura e mensagens à esquerda no
resto, envie
`{"op":"style","settings":{"look":"columns","design":{"nameWidth":30,"name":{"align":"right"},"message":{"align":"left"}}}}`.

| Chaves de `design` | Valores |
| --- | --- |
| arrange, nameWidth | line, columns ou stacked, e 10 a 80 (% da coluna dos nomes) |
| order | time, platform, avatar, badges e name, uma vez cada |
| hang, tight | booleanos: as linhas depois da primeira começam sob as palavras, e nenhum espaço entre mensagens |
| time, name, message, event, reply | hide, font (uma família, ou mono), size (6 a 96, 0 acompanha textSize), bold, italic, underline, caps, color, back, align (left, center, right), outline, outlineColor, after (o que vem depois do nome) |
| platform, avatar, badges, emotes | hide, size (8 a 160, 0 acompanha textSize), square, aside |
| row | fill, border, borderColor, round, padX, padY, gap, fit, align, frame (none, retro ou desk) |
| title | back, atrás do nome quando ele fica em cima da mensagem |

As cores são `#rrggbb`, `user` para a da própria pessoa, ou vazio para a do estilo.

## Filtros de rosto

`obs_face` faz tudo o que a página Filtros de rosto faz, no OBS deste computador. Veja [Filtros de rosto](FACE-FILTERS.pt-BR.md).

| op | o que faz |
| --- | --- |
| `gallery` | Os visuais (id, nome, grupo, se aceitam uma cor), os seus e os lugares. Com `look`, uma imagem dele. Não precisa do OBS. |
| `list` | As câmeras e fontes de imagem no OBS, e se o complemento está `ready`, `missing` ou esperando um `restart`. |
| `guide`, `write`, `read`, `check`, `render`, `use` | [Visuais próprios](FACE-LOOKS.pt-BR.md): o formato, guardar um com o arquivo dele, lê-lo de volta, conferi-lo, vê-lo num manequim, pô-lo na live. `write` com `fit` ajusta um `.glb` ou uma imagem como uma pessoa o usa. |
| `try` | Muda o visual na prévia privada, quando o streamer a ligou. Devolve o nome, nunca uma imagem. |
| `install` | Pergunta na janela e então instala o complemento. Quem chama não pode responder pela pessoa nem escolher o arquivo. |
| `status` | O que está numa câmera, os rostos vistos e o custo. Com `quality` (`automatic`, `fastest`, `lightest`, `glued`), muda como o rosto é seguido, também com `set` e `add`. |
| `set`, `add` | Coloca visuais: no lugar de todos os outros ou junto deles. `look` (ou vários com vírgulas), `file` ou `picture` com as opções dele, ou `layers`. `seconds` faz sair sozinho. |
| `remove`, `next`, `off` | Tira um pela `key` ou `look`, passa para o próximo (de um `group`), tira todos. |
| `picture` | Qualquer um destes num manequim, com `turn`, `tilt` e uma expressão (`doing`). Olhe antes de colocar algo. |
| `art`, `save_look`, `delete_look` | O texto de que um visual é feito, e os [visuais próprios](FACE-LOOKS.pt-BR.md). |

As imagens são sempre de um manequim: nenhuma resposta traz imagem, ponto ou pontuação de um rosto de verdade. Quando uma
resposta se perde, peça `status` antes de pedir de novo, porque `next` avançaria duas vezes.
