# Chat

Como a página de chat se comporta. Para o que cada gatilho e subação faz, veja a referência.

Use o [Chat flutuante](FLOATING.pt-BR.md) para ler mensagens por cima de um jogo com a janela principal fechada.

## A caixa de chat

- Uma caixa por plataforma. Ela fica desligada, com um ícone de usuário simples, quando não há conta conectada
  naquela plataforma: o chat é só de leitura. O TikTok usa a conta do navegador descrita abaixo. "Enviar para todos"
  deixa de fora uma plataforma sem envio configurado, e as linhas dela só oferecem Copiar.
- As ações ao passar o mouse seguem as regras da plataforma e o nosso papel nela (espectador, VIP, moderador,
  moderador principal, streamer): ninguém pode banir ou dar castigo no streamer nem em si mesmo, moderadores
  deixam uns aos outros para o dono, e um espectador só recebe Responder e Copiar.
- Uma mensagem da Twitch que começa com `/me` é mostrada em itálico, na cor de quem enviou.
- O que você envia para a Kick, YouTube ou TikTok aparece na hora e é substituído pela cópia da própria
  plataforma quando ela volta (um envio que falha tira a linha e diz por quê). O registro diz quanto tempo cada envio levou.
- Um `@name` que é de uma das nossas contas conectadas fica sobre um selo, para se destacar. O selo segue
  o tema (claro e escuro).
- Emotes comuns usam a mesma altura em mensagens com ou sem texto. O power-up da Twitch de deixar um emote
  gigante amplia o emote marcado pelo power-up.

## Prévias de links

O chat e o cartão de cada pessoa mostram até duas prévias abaixo de cada mensagem. Clique na prévia
para abrir o link ou use o botão direito para copiar o endereço sem parâmetros de rastreamento.
Em **Chat > Opções > Prévias de links**, desative todas as prévias ou escolha os sites que quiser.

As prévias vêm ativadas para clipes e vídeos da Twitch, vídeos e playlists do YouTube, Spotify,
clipes da Kick, vídeos do TikTok e faixas e playlists do SoundCloud. Quando você lê a conversa,
o Streamerz consulta cada site selecionado sobre os links dele. Para ver os detalhes da Twitch,
entre na sua conta. Se faltarem os detalhes, a prévia mostra o site e o endereço. Outros links
continuam como texto. O modo de economia de memória desativa as prévias.

## Conta e busca do TikTok

Em Contas > TikTok > Conta do navegador, escolha Instalar. Abra a página de extensões do seu navegador
Chromium, ligue o modo de desenvolvedor, escolha "Carregar sem compactação" e selecione a pasta mostrada pelo
Streamerz. Ao atualizar uma instalação existente, recarregue a extensão depois que o Streamerz gravar os novos arquivos.

Entrar abre o TikTok nesse navegador. É o único login do TikTok que o Streamerz usa: a conta do navegador
fornece busca, leitura autenticada e envio. Logins antigos separados de conta e de bot não são mais
usados. O canal próprio de uma conta antiga é preservado ao carregar as configurações; os cookies salvos dela não são
levados para as novas configurações. A leitura comum de uma LIVE pública continua funcionando sem a extensão.

A foto da conta do navegador aparece em Contas, na caixa de escrever e no pop-up de conta única dela. As fotos
de canais usam o mesmo cache, com busca assinada quando a extensão está pronta e uma consulta pública nos outros casos.

O seletor de canal busca no TikTok pela extensão, com nomes, fotos, número de seguidores e
se está ao vivo. Um link colado ou @handle continua funcionando quando a busca não está disponível. Usar meu próprio canal seleciona
a conta do navegador. Uma instalação nova sem canal escolhido usa o canal dessa conta automaticamente.

A extensão carrega o TikTok dentro de um documento oculto do navegador, com imagens, vídeo, fontes, telemetria
e atualizações de feed bloqueados. Nenhuma aba ou janela auxiliar abre. O modo de segundo plano do navegador deixa a extensão funcionar depois
que todas as janelas do navegador fecham; sair do navegador de propósito a desconecta. Entrar pode exigir uma janela
visível do navegador, mas o uso normal nunca exige ir a uma página auxiliar. Um contexto descartado é
recriado no próximo pedido. Um envio cuja resposta se perdeu nunca é repetido automaticamente.

Contas distingue uma extensão conectada, um contexto carregando, uma conta pronta e um login necessário.
O envio fica desligado até a conta do navegador estar pronta. Mudanças de sessão atualizam a identidade
e reconectam um leitor ativo com a nova sessão. Os cookies do leitor ficam na memória e nunca são salvos.
Fechar o Streamerz ou remover a integração libera o contexto oculto. Remova a extensão do
navegador também se não for mais usá-la.

Para medir o consumo com outras abas abertas, use o Gerenciador de tarefas do navegador. Inclua o Streamerz for TikTok
e o quadro oculto do TikTok dele. Os custos compartilhados do navegador, da rede e da GPU são separados. Ferramentas de desenvolvedor e um
Gerenciador de tarefas aberto podem afetar as leituras de CPU; deixe o contexto se estabilizar antes de medir.

Respostas no TikTok acrescentam `@handle` à mensagem, usando o identificador de quem escreveu, e não o nome de exibição.
O mesmo identificador é usado nas sugestões de menção e nos links de perfil. Enviar para todos inclui o TikTok e usa
a conta do navegador dele, seja qual for a conta escolhida nas outras plataformas.

Emojis Unicode e as 24 carinhas do próprio TikTok (`[laughcry]`, `[heart]`...) podem ser enviados: ficam na aba TikTok
do seletor, as mesmas que a página do TikTok oferece. As figurinhas de um fã-clube são mostradas quando recebidas, mas
o TikTok não diz a nenhuma página quais delas uma pessoa pode enviar. Por isso o seletor não as mostra, e um código de
figurinha colado gera uma explicação antes de qualquer coisa ser publicada.

O TikTok também acompanha exclusões de mensagens recebidas e do histórico de um usuário, comentários fixados e cancelamentos
explícitos de fixação. Avisos de pausa e retomada aparecem no chat sem desconectá-lo. O limite de 150 caracteres
inclui a @menção de uma resposta; um rascunho grande demais fica na caixa de escrever para ser encurtado.
Veja [o que o TikTok permite](TIKTOK.pt-BR.md) para os caminhos aceitos e os limites do que foi verificado.

## Comandos de chat da Twitch

A API de chat da Twitch envia texto como texto, então o Streamerz transforma um comando digitado na caixa na chamada
que ele representa. Digite `/` na caixa de chat da Twitch e uma lista abre acima dela com cada comando, o que recebe e
o que faz (setas ou Tab para escolher, Enter para completar, Escape para fechar). Um comando com valores comuns
os lista depois do nome: `/commercial ` oferece 30, 60, 90, 120, 150 e 180. O Streamerz não adivinha
o que o seu papel permite: todo comando é listado, é tentado, e o chat mostra a resposta da própria Twitch se
ela recusar. A única coisa sabida de antemão é que um canal que não é afiliado nem parceiro da Twitch
não pode rodar anúncios (lido do canal ao conectar), então `/commercial` não é oferecido lá.
A Twitch documenta `/commercial` como exclusivo do streamer (Helix, "Start Commercial"); o próprio site do twitch.tv
pode deixar outros fazerem isso, mas por uma chamada que o login do Streamerz não pode fazer.

| Comando | O que faz | Precisa |
| --- | --- | --- |
| `/commercial 30` | Roda um anúncio de 30, 60, 90, 120, 150 ou 180 segundos. | o dono |
| `/clear` | Limpa o chat. | um moderador |
| `/delete ID` | Apaga uma mensagem. | um moderador |
| `/timeout NAME [length] [reason]` | Dá um castigo; a duração é `90`, `10m`, `2h`, `1d`, `1w` (10 minutos se omitida). | um moderador |
| `/ban NAME [reason]`, `/unban NAME` | Bane ou retira um banimento ou castigo. | um moderador |
| `/slow [seconds]`, `/slowoff` | Modo lento, de 3 a 120 segundos (30 se omitido). | um moderador |
| `/followers [length]`, `/followersoff` | Só para seguidores; um número sozinho são minutos. | um moderador |
| `/subscribers`, `/emoteonly`, `/uniquechat` (e o mesmo com `off`) | Liga ou desliga um modo do chat. | um moderador |
| `/raid NAME`, `/unraid` | Começa ou cancela um raid. | o dono |
| `/shoutout NAME` | Dá um shoutout a um canal. | um moderador |
| `/mod NAME`, `/unmod NAME`, `/vip NAME`, `/unvip NAME` | Muda quem modera ou é VIP. | o dono |
| `/announce TEXT` (`blue`, `green`, `orange`, `purple` depois, para uma cor) | Publica um anúncio. | um moderador |
| `/marker [description]` | Adiciona um marcador na live. | o dono |
| `/me TEXT` | Uma mensagem de ação: enviada como está. | qualquer pessoa |

A caixa da Kick lista os comandos que a API da Kick consegue fazer (da página de ajuda "KICK chat commands"): `/ban`,
`/unban`, `/timeout <user> [seconds]` e `/title`. Os outros (modo lento, só para seguidores, `/clear`...) não têm
chamada na API da Kick, então não são oferecidos.

Um comando que o Streamerz não conhece não é enviado (apareceria como texto puro no chat). No modo de desenvolvimento
nada é enviado: o chat mostra o que teria sido.

## No topo de um chat

- Uma mensagem fixada em um chat aparece como um cartão com quem a fixou e o tempo que falta.
- Uma enquete ou um palpite em andamento aparece como um cartão com a parcela de cada opção (no palpite, os pontos nela),
  o tempo que falta e, por um tempo curto depois que termina, o resultado.
- Recompensas e power-ups (veja "Recompensas, power-ups e presentes" abaixo).
- Os emblemas são as imagens e etiquetas da própria plataforma, e a acompanham quando ela os muda. Até 3 de cada pessoa
  aparecem no chat (**Opções** tem o número, de 1 a 10, e uma chave para ocultá-los). O cartão do usuário mostra todos.
- A dica de um emblema diz o que ele significa; a de um emote, de onde vem (Twitch, 7TV, BetterTTV...).

## Recompensas, power-ups e presentes

Cada um aparece no chat como os presentes do TikTok: um ícone, quem, o quê, uma imagem quando há, e o preço.

| O quê | Mostrado como | Precisa |
| --- | --- | --- |
| Uma recompensa personalizada com texto (Twitch) | Um cabeçalho sobre a mensagem: a imagem, o nome e o preço da recompensa na imagem de pontos do próprio canal | Nada: a mensagem do chat diz com qual recompensa veio (o nome, o preço e a imagem vêm da API web pública da Twitch) |
| Uma recompensa personalizada sem texto (Twitch) | Uma linha com o mesmo | Um login com o escopo de resgates (o do dono; a Twitch decide se o de um moderador pode). Sem um, nada avisa: o socket público da Twitch recusa o tópico de resgates |
| Uma recompensa automática (destacar minha mensagem, desbloquear um emote, efeitos de mensagem, emote gigante, comemoração na tela) | Uma linha com nome, preço e, no caso de um emote, a imagem (gigante: grande) | O mesmo. A mensagem de um destaque, de um envio fora do modo só inscritos, de um efeito ou de um emote gigante também é destacada, com ou sem login |
| Um power-up de Bits, inclusive os personalizados | Uma linha com o que foi usado e os Bits | Um login com o escopo `bits:read` (a Twitch decide quem pode) |
| Uma sequência assistida (Twitch) | Uma linha com a sequência | Nada |
| Uma mensagem gigante | O último emote desenhado grande | Nada |
| Uma recompensa (Kick) | Uma linha com o nome, o preço e a cor da recompensa | Nada: a lista de recompensas do kick.com dá o preço |
| Um presente (TikTok) | Uma linha com a imagem e as moedas | Nada |

A Twitch decide quem recebe cada evento: o login de um moderador pode ser recusado em alguns, e o Streamerz diz isso
uma vez no registro.

## Quando uma live para

Cada chat avisa quando a plataforma dele não está ao vivo: "a live terminou" (Twitch, Kick, YouTube e TikTok avisam
quando isso acontece), "esperando a live começar" (YouTube e TikTok, que ficam de olho) ou "não
conectado". O aviso fica acima da caixa de chat com Reconectar (não para uma live encerrada: o chat continua
conectado e ainda pode receber mensagens) e Ocultar chat. Um chat oculto sai de todas as visões, e as fixações e
enquetes vão junto; Opções > "Mostrar chat da ..." o traz de volta.

## Nosso papel

O acesso ao YouTube Studio e as permissões de um moderador de chat ao vivo são coisas separadas. Conecte seu canal
pessoal do YouTube no Streamerz e selecione o canal que você modera. Apagar mensagens do chat ao vivo e
dar castigo ou banir pessoas pode usar a API oficial com a conta OAuth de um moderador do chat ao vivo.
Aprovar mensagens retidas do chat do YouTube ainda usa o Studio ou a aba opcional do navegador conectado.
[Apagar uma mensagem](https://developers.google.com/youtube/data/reference/rest/v3/liveChatMessages/delete),
[aplicar um castigo ou banimento](https://developers.google.com/youtube/data/reference/rest/v3/liveChatBans/insert),
[API do chat ao vivo](https://developers.google.com/youtube/data/reference/rest/v3/liveChatMessages).

O Google documenta uma lista de moderadores padrão do chat ao vivo para donos e contas com permissão de
gerenciar comentários no canal. Ela omite moderadores gerentes e canais inativos, então a lista
não define o papel de todos os moderadores. [Listar moderadores do chat](https://developers.google.com/youtube/data/reference/rest/v3/liveChatModerators/list).

A aprovação do AutoMod da Twitch e as outras ferramentas de moderação aceitas usam a Twitch diretamente. O evento
público de raid da Twitch informa o canal de origem e a contagem de espectadores. A aba opcional do navegador informa os
marcadores individuais de raid que aparecem no chat de moderador da Twitch. O TikTok tem uma conta de navegador separada para
operações assinadas de chat e moderação, que você também pode fazer na própria interface do TikTok.
[API de moderação da Twitch](https://dev.twitch.tv/docs/api/reference/moderation),
[evento de raid da Twitch](https://dev.twitch.tv/docs/eventsub/reference/channel/#channel-raid).

Ao conectar, o Streamerz pergunta o que a conta logada é em cada canal: a lista de moderadores do canal na
Twitch, o endpoint do próprio usuário na Kick (moderador ou dono, sem login); no YouTube, isso vem
das nossas mensagens anteriores no histórico do chat, e da próxima que enviarmos. Nada que um papel "possa"
fazer é presumido além do que as plataformas documentam: as chamadas são feitas e a resposta da plataforma é mostrada. Os
eventos que a Twitch não entrega a uma conta (um moderador pedindo os do dono) são recusados pela Twitch e avisados
uma vez no registro.

## Conexões que caem

O leitor de cada plataforma observa o silêncio e reconecta sozinho:

- YouTube: uma leitura que falha é repetida na mesma página, com 1, 2, 4, 8 e depois 15 segundos de intervalo. Depois de oito
  falhas seguidas a live é procurada de novo, e a página do chat é aberta outra vez se ela ainda estiver no ar.
- Kick: depois de um minuto em silêncio o servidor recebe um ping; sem resposta em 20 segundos o socket é trocado.
- Twitch: o socket é trocado quando nenhum keepalive chega no tempo de keepalive mais 20 segundos.
- Leituras nunca esperam mais de 15 segundos entre tentativas, e uma queda é registrada uma vez.

O YouTube encontra sozinho a live de um canal. O canal pode ser um `@handle` ou um ID de canal
(`UC...`); um ID de vídeo só é preciso para ler uma live que não é a atual do canal.
