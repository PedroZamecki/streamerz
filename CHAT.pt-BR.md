# Efeitos de chat

Tudo o que os chats das próprias plataformas mostram, e o que o chat do Streamerz (e o cartão do usuário) faz com isso.

- **Mostrado**: no chat, como a plataforma mostra (ou perto disso).
- **Destacado**: a mensagem está lá, separada (um fundo, uma barra e o nome acima).
- **Evento**: uma linha própria: ícone, quem, o que aconteceu e o que a pessoa escreveu junto.
- **Ainda não**: possível, não feito.
- **Não**: a plataforma não entrega isso a apps (ou o próprio chat dela não mostra).

Os eventos vêm dos gatilhos (`engine/chatlog.rs`, `event_of`), então todo gatilho que dispara um deles também o
coloca no chat, seja quem for que o leia. Teste sem um canal ao vivo: `FireTrigger` (modo de desenvolvimento).

## Mensagens, em todas as plataformas

| Efeito | Twitch | Kick | YouTube | TikTok |
|---|---|---|---|---|
| Texto, cor do nome | Mostrado | Mostrado | Mostrado | Mostrado |
| Emblemas (como imagens, com o nome no cartão do usuário) | Mostrado | Mostrado | Mostrado | Mostrado |
| Emotes (da plataforma, 7TV, BTTV, FFZ) | Mostrado | Mostrado | Mostrado | Mostrado |
| Emotes animados (Opções > Emotes animados) | Mostrado | Mostrado | Mostrado | Mostrado |
| Respostas ("Respondendo a") | Mostrado | Mostrado | Não | Não |
| Mensagem apagada (riscada, ou removida nos outros lugares) | Mostrado | Mostrado | Mostrado | Mostrado |
| Usuário com castigo ou banido (as linhas dele somem) | Mostrado + Evento | Mostrado + Evento | Mostrado | Não |
| Mensagem fixada, quem fixou, tempo restante | Mostrado | Mostrado | Mostrado (sem fim) | Mostrado (cancelamento explícito) |
| Chat limpo | Ainda não | Ainda não | Não | Não |

## Twitch

| Efeito | Situação |
|---|---|
| Cheer (Bits) | Evento (a mensagem já é uma linha do chat) |
| Cheermotes como imagens ("Cheer100") | Ainda não: aparecem como palavras |
| Inscrição, renovação com a mensagem, inscrição presenteada, gift bomb | Evento |
| Raid | Evento |
| Resgate de pontos de canal, com o texto digitado | Evento |
| Mensagem destacada (pontos de canal) | Destacado |
| Primeira mensagem de todas no canal | Destacado |
| Power-ups: emote gigante, efeito de mensagem | Destacado (desenhado no tamanho normal, sem animação) |
| Anúncio, na cor dele | Evento |
| Hype Chat (mensagem fixada paga) | Ainda não: aparece como mensagem |
| Doação de caridade, Hype Train, metas | Não (o chat da Twitch os mostra fora das mensagens) |
| Chat compartilhado (mensagens dos outros canais) | Mostrado (o canal deles ainda não é indicado) |

## Kick

| Efeito | Situação |
|---|---|
| Inscrição, renovação, inscrições presenteadas | Evento |
| Kicks (com a mensagem) | Evento |
| Resgate de recompensa do canal | Evento |
| Host / raid | Ainda não |

## YouTube

| Efeito | Situação |
|---|---|
| Super Chat (valor e mensagem) | Evento (uma cor só, não a cor do YouTube por valor) |
| Super Sticker | Evento (a figurinha ainda não é desenhada) |
| Novo membro, marco de membro (com mensagem), assinaturas presenteadas | Evento |
| Enquete | Na página Enquetes |

## TikTok

| Efeito | Situação |
|---|---|
| Presente (um combo uma vez, quando termina) | Evento |
| Seguida, compartilhamento, inscrição | Evento |
| Curtidas, entradas | Não (o TikTok as mostra como avisos passageiros, demais para listar) |
