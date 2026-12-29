# O módulo do Streamerz para o OBS

Um módulo opcional do OBS que responde a alguns pedidos na conexão com o OBS que o Streamerz
já tem (o vendor `streamerz` do obs-websocket). Ele não abre porta nenhuma e não roda
nada até o Streamerz pedir. Ele faz cinco coisas:

- **Vínculos de cenas que o próprio OBS troca.** Com o Aitum Vertical, vincular uma cena
  principal a uma vertical grava o vínculo do próprio Aitum (o mesmo da caixa Link dele), então
  o OBS troca a tela vertical no momento em que a cena principal muda, sem espera,
  mesmo com o Streamerz fechado. Sem o módulo, o Streamerz guarda o vínculo e
  troca o Aitum no evento do OBS, o que exige um pedido e só funciona enquanto ele roda.
- **A imagem do próprio OBS na página Transmissão.** O OBS copia a imagem que acabou de fazer, pequena, na placa de vídeo
  que já usa, e o Streamerz mostra essa mesma cópia: no Linux ela nunca sai da placa, nos outros sistemas passa por
  memória compartilhada. Nada é codificado, enviado nem desenhado uma segunda vez, então o que você vê é o que o OBS faz, overlays 3D
  inclusive. Para quando a página não está na tela. Sem o módulo (ou com o OBS em outro computador) o Streamerz
  pede 5 capturas de tela por segundo.
- **Listas do Aitum atualizadas.** Cenas verticais criadas no Streamerz aparecem na hora no painel do Aitum. Com o módulo 1.0.0
  elas precisavam que o OBS fosse reiniciado.
- **Transições.** Adicionar, mudar e remover transições, o que a conexão do próprio OBS não faz.
- **Achar fontes pesadas.** Um perfil de um segundo do que o OBS gasta em cada
  fonte e filtro.

## Instalar pelo Streamerz

Abra **Transmissão > Diagnóstico de Plugins do OBS**. Escolha **Instalar módulo** ou **Atualizar módulo**.
Revise o arquivo do plugin e confirme na janela do Streamerz. Você pode deixar o OBS aberto. Só uma versão assinada do módulo do Streamerz é instalada, e suas
cenas, saídas e configurações do OBS continuam iguais. A página **Complementos** mostra as
versões instalada, em uso e mais recente, e pode desfazer uma atualização.

- Inicie o OBS, ou reinicie-o quando transmissões, gravações e outras saídas estiverem paradas.
  O Streamerz nunca fecha o OBS. Ele confere a versão carregada na próxima conexão.
  Use **Verificar de novo** depois de mudanças manuais. Se o OBS pular o módulo, veja o
  Plugin Manager dele e inicie fora do Safe Mode.
- No Linux nativo o arquivo vai para
  `$XDG_CONFIG_HOME/obs-studio/plugins/streamerz-obs/bin/64bit` (normalmente
  `~/.config/obs-studio/plugins/streamerz-obs/bin/64bit`). No Windows a pasta
  compartilhada é `%ProgramData%\obs-studio\plugins\streamerz-obs\bin\64bit`.
  É preciso acesso de escrita. O Streamerz move a DLL carregada no Windows direto para a pasta de backup.
- Antes de atualizar, o Streamerz guarda o binário anterior e qualquer binário antigo
  `streamerz-profiler` em `streamerz-backups`, ao lado de `plugins`.
  Para voltar atrás, feche o OBS, tire o binário novo da pasta de plugins e
  coloque o binário salvo de volta na pasta de plugin correspondente com o nome de arquivo
  original, removendo o prefixo UUID do backup. Carregue só um módulo por vez.
- O instalador de versões aceita uma única instalação nativa x86-64 do OBS 32 ou 33.
  Abra o OBS uma vez para ele gravar a versão. Em uma conexão remota, use o Streamerz
  no computador do OBS. Várias instalações, modo portátil e sandboxes precisam de
  instalação manual. O diagnóstico continua conferindo pelo WebSocket o que está disponível.

## Compilações de desenvolvimento

Uma compilação de desenvolvimento do Streamerz nunca usa o módulo publicado. Ela usa a compilação mais nova da pasta `streamerz-obs`
ao lado deste repositório, sem assinatura, e a página **Complementos** diz isso. **Compilar de novo** ali o compila. Uma nova
compilação substitui sozinha o módulo no OBS, com um backup, e roda na próxima vez que o OBS abrir. Veja
"Add-ons in development" em [DEVELOPING.md](../DEVELOPING.md).

## O repositório dele

O módulo fica em [streamerz-obs](https://github.com/PedroZamecki/streamerz-obs), com a compilação, os testes em
um libobs isolado, os pedidos (`docs/PROTOCOL.md` lá) e os passos de instalação manual. Cada versão traz um
`component.json` e um `SHA256SUMS` assinados com a chave daquele repositório, fixada aqui em
`assets/component-keys.json`. O Streamerz baixa o mais novo que serve (`src/addons.rs`), confere, guarda os
dois mais novos na pasta `addons` ao lado das configurações e coloca um no lugar depois que você confirma.

Para desinstalar, feche o OBS e remova a pasta `streamerz-obs`. Vínculos já
gravados ficam no OBS como do próprio Aitum (desfaça-os antes para removê-los). Este caminho
vale para pacotes nativos de 64 bits no Linux. Compilações em sandbox usam os próprios caminhos de plugin.

## Vínculos de cenas

O Aitum guarda um vínculo na cena principal, nas configurações dessa cena, como
`"canvas": [{"width": 1080, "height": 1920, "scene": "Vertical Game"}]`: o
tamanho da tela vertical e o nome da cena dela. Ele o aplica quando a cena de programa principal
muda ou uma transição começa, e o renomeia junto com a cena. O módulo
grava exatamente isso, na thread de interface do OBS, onde o Aitum também lê e grava, e
responde o que o OBS passou a ter:

- `scene_links` com `width` e `height`: as cenas principais vinculadas em uma tela
  vertical desse tamanho, como `sceneUuid`, `sceneName` e `scene` (o nome da vertical).
- `scene_link` com `sceneUuid` (uma cena principal), `width`, `height` e `scene` (o nome
  da cena vertical, vazio para desvincular). Recusa uma cena que não está na tela
  principal (`no_scene`) e uma cena vertical que não está em uma tela desse tamanho
  (`no_vertical`), sem mudar nada. Vínculos com outros tamanhos de tela são mantidos.

O Streamerz lê os vínculos junto com o studio e os mostra como do próprio OBS
(`native: true` em `sceneLinks`). Vincular pela página Transmissão, por `scene.link` ou por uma
montagem de visual inteiro grava pelo módulo quando ele existe; se o OBS recusar,
o Streamerz guarda o vínculo ele mesmo. Vínculos que o Streamerz guardava antes de o módulo ser
instalado continuam funcionando. Em Cenas vinculadas, escolha **Salvar no OBS** ao lado de um
vínculo local existente para transferi-lo. Clique com o botão direito em uma cena e use **Cenas vinculadas** para vinculá-la marcando
cada cena, como no menu do próprio Aitum. Depois de uma mudança o módulo pede ao Aitum que a mostre na hora. O módulo procura conflitos na thread de
interface do OBS. Uma edição conflitante no OBS deixa os dois vínculos intactos.

## Transições

**Transições**, no topo da página Transmissão, lista as do OBS, com a que está em uso e o tempo dela. Clique com o botão direito
em uma cena principal para **Transição**, para dar a essa cena a dela própria. **Novo stinger** cria um animado a partir de um estilo,
três cores, palavras, uma imagem e um som, e mostra os quadros antes de adicionar qualquer coisa. **Usar um vídeo** aceita um
arquivo que você tenha.

Um stinger é uma página desenhada quadro a quadro em um navegador Chromium oculto e salva como WebM com transparência (VP9),
no tamanho da tela. O OBS toca o arquivo: nada do Streamerz roda durante a transição. Os arquivos ficam na
pasta `stingers` ao lado das suas configurações, e editar um ali o gera de novo.

A tela vertical do Aitum Vertical tem transições próprias. Com **Usar a mesma transição na tela vertical**
ligado, escolher ou adicionar uma faz o mesmo lá, e um stinger novo ganha um segundo filme da altura daquela tela.
Um feito antes ganha com **Usar lá também**. O OBS recusa mudanças ali enquanto o Aitum transmite ou grava.

## Filmes no lugar de páginas

Uma fonte de navegador trabalha o tempo todo, mesmo para um fundo que só fica girando. **Deixar o OBS mais leve** (o menu no
topo da página Transmissão, ou o assistente) olha cada página de overlay que o OBS mostra. Uma que nada pode mudar (sem chat,
eventos, relógio, rede ou mídia) é desenhada uma vez em um navegador Chromium oculto e vira um filme em repetição, ou uma imagem
quando ela nunca se move. Ele assume o nome, o lugar, o tamanho e os filtros da página em todas as telas. A página fica na cena,
oculta e não carregada, como "Name (page)", então **Voltar ao que era** é exato.

Com o módulo, o OBS toca o filme como a fonte **Streamerz film** (`streamerz_film`): as imagens dele são guardadas do jeito que
as placas de vídeo as leem, então nada é decodificado, e ele pode ser transparente. Sem ele, um filme é um vídeo H.264 e
os transparentes continuam como páginas. Um filme com som (raro, pedido pelo assistente) é sempre um vídeo.

Os filmes ficam em `films` ao lado das suas configurações, com o que foi feito em `made.json`. Quando um overlay muda, a página diz
que o filme dele mostra o visual antigo, e **Fazer de novo** o desenha outra vez. Nada é feito enquanto o OBS está ao vivo ou
gravando. Se for remover o módulo, devolva as páginas antes: o OBS não mostra nada em uma fonte que não conhece.

## Como ler uma amostra

- A 60 FPS cada quadro tem cerca de 16,7 ms. Uma linha é marcada quando o tempo de CPU ou de GPU
  dela usa pelo menos um quarto do intervalo de quadro do OBS. É uma pista para
  investigar. A renderização e o trabalho da GPU podem se sobrepor, então evite somar esses valores.
- O tempo de CPU inclui as chamadas de atualização e renderização da fonte. A medição de GPU está disponível
  com contadores compatíveis. Novas sessões de medição de GPU usam Direct3D 11. O OpenGL no Linux
  pode não devolver tempo de GPU. Leituras que faltam ficam em branco.
- O OBS mede fontes compartilhadas em todas as passagens de renderização delas. Uma fonte pode aparecer nas
  duas telas. O custo a mais de um filtro síncrono é estimado subtraindo
  o tempo gasto renderizando o alvo dele. Efeitos que fazem várias passagens podem
  se sobrepor. Compare as medições de antes e depois.
- Os medidores do OBS cobrem o trabalho dentro do quadro do OBS. Processos separados do navegador, threads
  de decodificador, elementos individuais dentro de uma página, uso de memória e a porcentagem de CPU
  do sistema inteiro ficam fora desta medição. Mantenha chat e alertas em fontes
  separadas para comparar os tempos de renderização.
- O módulo devolve até 512 entradas públicas, grupos e filtros ativados somados.
  O Streamerz mantém as 128 maiores leituras e marca relatórios incompletos. Ele
  devolve nomes de fontes e filtros, dados de tempo e o orçamento de quadro. Nunca
  pede configurações nem capturas de tela para medir as fontes.

## Acesso pelo MCP

Leia `studio.module` em `stream_studio`. A ação `doctor.module` atualiza o
estado da instalação local. `doctor.install` pede uma revisão privada na
janela do app. Quem chama não pode indicar um binário nem um destino, nem aprovar
o próprio pedido. `doctor.check` atualiza o que o vendor conectado sabe fazer.
Confira `loadedVersion`, `profiling`, `links` e `adopt` separadamente de `installed`.

Chame `stream_action` com `action: "studio.profile"` e o `connectionId` e a
`generation` atuais em `value`. Um relatório pronto inclui
`budgetMs`, `measuredAt` (milissegundos Unix), `truncated` e linhas ordenadas pelo
maior entre `cpuMs` e `gpuMs`. Cada linha inclui o nome de uma fonte, o nome de um filtro
(vazio para fontes), `tickMs` (já contado no tempo de CPU) e `heavy`.
O relatório mais recente também está disponível como `studio.profile` na visão Stream.
Um módulo ausente devolve `missing`. Uma medição que não dá certo devolve
`failed`. Informe a limitação e nunca a substitua pelas estatísticas gerais do OBS.

O módulo aceita `profile_begin` e um único `profile_read` com o
token devolvido, depois de um segundo. Uma sessão existente com resultados é lida
direto. O OBS compartilha um só conjunto de chaves do profiler. Evite abrir ou fechar
outro profiler durante a amostra de um segundo. Um pedido interrompido para a
amostragem sozinho no primeiro quadro de vídeo do OBS depois de quatro segundos.

## Filtros de rosto (1.17.0)

São um plugin à parte, o `streamerz-face`, na mesma versão assinada: este módulo nunca o carrega nem sabe dele,
e o Streamerz só o baixa depois de um sim. Como usar está em [Filtros de rosto](FACE-FILTERS.pt-BR.md).

O Streamerz fala com ele pelo obs-websocket (vendor `streamerz-face`, pedido `filter`): ele diz quais visuais vão em qual
câmera e quais palavras está esperando ouvir. O que as respostas trazem está no `docs/PROTOCOL.md` do próprio módulo. O que está ligado
não fica na coleção de cenas: o Streamerz guarda na memória e coloca de novo quando o OBS ou uma coleção de cenas volta.
