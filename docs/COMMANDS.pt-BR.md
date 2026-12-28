# Comandos de chat integrados

Adicionados uma vez na primeira execução, no grupo Built-in: edite, desligue ou dê outros apelidos a eles como a qualquer comando
(os apagados continuam apagados). Funcionam em todas as plataformas, respondendo onde foram digitados.

- `!commands`: os comandos que funcionam aqui e que quem perguntou pode usar.
- `!command add !name text`, `!command edit !name text`, `!command remove !name`,
  `!command platforms !name twitch,kick,youtube,tiktok` (ou `all`), `!command show !name` (moderadores).
- `!so user` (moderadores): "Go check out user at …" com o link daquela plataforma; na Twitch também o
  shoutout da própria Twitch.
- `!uptime`: há quanto tempo a live desta plataforma está no ar (não no TikTok).
- `!title`: o título da live nesta plataforma; moderadores o definem com `!title new title`.
- **Filas**: suas filas e a Padrão, com o que está rodando e esperando em cada uma; adicionar, editar, excluir,
  Bloqueante, pausar ou retomar (uma ou todas) e limpar. **Pendentes** lista as execuções esperando.
- **Histórico**: as últimas 100 execuções (ações marcadas com Excluir do histórico ficam de fora), com as
  variáveis de quando entraram na fila e de depois da execução; **Executar novamente** coloca outra na fila com os mesmos argumentos.
- **Globais**: todas as globais e globais de usuário, persistidas ou não; adicionar, editar e excluir globais (isso dispara
  os mesmos gatilhos de Global (Set)). Globais de usuário são só mostradas.
- **Grupos**: adicionar e excluir grupos de usuários (os gatilhos Added/Removed deles disparam). As pessoas entram pelo chat.
- **Servidores**: os servidores WebSocket, HTTP e UDP, clientes WebSocket e servidores WebSocket personalizados.
- **Contas**: uma linha por plataforma (Twitch, YouTube, Kick, TikTok): conectada ou não (e por quê), o
  **Canal** para ler e moderar (vazio: o seu; uma URL ou @name funciona, então um moderador pode usar a
  própria conta no canal de outra pessoa, sem nada próprio para transmitir), **Conectar**,
  **Conectar ao iniciar** e **Entrar** para a sua conta e um bot opcional, com as fotos. O chat é
  enviado como o bot quando há um conectado. **Avançado…** tem o resto:
  - Kick: enviar precisa do seu próprio app da Kick (kick.com > Settings > Developer > Create app, redirect URL
    `http://127.0.0.1:45563/callback`, todos os escopos; a conta do bot só recebe o pedido de chat). Cole o client ID e o secret dele e depois entre. Ler
    o chat não precisa de login.
  - YouTube: o ID do vídeo (vazio: a live do canal) e o seu cliente OAuth do Google, necessário para enviar:
    console.cloud.google.com > New project > ative a **YouTube Data API v3** > tela de consentimento OAuth
    (External, depois **Publish app**; apps não publicados desconectam você a cada 7 dias) > Credentials > Create
    OAuth client ID, tipo **Desktop app**. Cole o ID e o secret dele e depois entre. O Google avisa que o app
    não foi verificado: ele é seu, então continue. Ler o chat não precisa de login.
  - TikTok: ler uma LIVE pública não precisa de login e espera enquanto o canal está fora do ar. Conta do navegador >
    Instalar instala a extensão para busca de canais, leitura autenticada e envio. Entrar abre o
    TikTok no seu próprio navegador; o uso normal roda em um contexto oculto, sem aba auxiliar. O modo de segundo
    plano deixa o navegador funcionar com todas as janelas fechadas. Veja [Chat](CHAT.pt-BR.md#conta-e-busca-do-tiktok).
- **Enquetes**: comece e encerre enquetes na Twitch e no YouTube e acompanhe os votos; comece, feche, resolva e
  cancele palpites da Twitch.
- **Apps de live**: conexões com o OBS Studio e o Streamlabs Desktop.
- **Configurações**: opções da janela e o nome desta instância (o que GetInfo informa).
- **Registro**: cada linha com o nível (debug, info, warning, error, fatal) em cor, um filtro de nível e uma
  busca.
- **Falhas**: os relatórios de falha, para ler, enviar como issue do GitHub ou excluir.
- **Backups**: um backup das configurações e dos dados da Comunidade é feito quando uma versão nova inicia pela primeira vez
  (os 10 últimos são mantidos); fazer backup agora, restaurar (o Streamerz reinicia) ou excluir.

A janela volta como foi deixada: tamanho, aba e a visão do chat.

Os downloads ficam em `cache/` ao lado do arquivo de configurações: imagens (no máximo 50 MB; as mostradas há
mais tempo saem primeiro), as listas de emotes BTTV/FFZ/7TV dos canais e os endereços das fotos das contas (usados na
hora, buscados de novo em segundo plano depois de um dia). Apagar a pasta é seguro.

A barra de baixo conta as conexões configuradas (plataformas, conexões com o OBS e o Streamlabs Desktop,
StreamElements, Streamlabs, DonorDrive), por exemplo "● 3/5 connected". Clique para ver o estado de cada uma (conectada,
conectando, ou não e por quê), com **Tentar novamente** e **Configurações** (a aba dela).
