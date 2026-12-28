# TikTok / Chat (subações)

Publicar mensagens no chat da live do TikTok.

## Send Message to Live Chat

- Classe: subação
- Código: 43001
- Tipo: TikTokSendMessage
- Categoria: TikTok/Chat
- Requisitos: envio do TikTok configurado (Contas > TikTok > Conta do navegador), a extensão Streamerz for TikTok conectada e a live do canal sendo lida

Envia uma mensagem ao chat da live do TikTok, como a conta do TikTok logada no navegador com a extensão. As mensagens esperam a vez: no máximo uma a cada 2 segundos, a menos que Contas > TikTok > Configurações diga outra coisa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Mensagem | `text` | O texto a enviar. Variáveis como `%user%` são preenchidas primeiro. |

Campos antigos de escolha de conta que foram importados são preservados, mas ignorados. A conta do navegador sempre envia.

### Argumentos

Nenhum valor definido.

### Observações

- O TikTok não tem um jeito oficial de enviar mensagens ao chat da LIVE. A extensão usa um quadro offscreen do TikTok enquanto o Streamerz está aberto; nenhuma aba auxiliar aparece. Os próprios scripts do TikTok assinam a mensagem.
- A mensagem vai para a live que o Streamerz está lendo (Contas > TikTok > Canal). O TikTok aceita até 150 caracteres. Mensagens maiores são recusadas com um motivo, sem enviar uma cópia encurtada.
- Toda mensagem do TikTok (esta subação, respostas de comandos e o que é digitado na aba Chat) sai em uma fila, em ordem, separada pelo menos pela espera definida em Contas > TikTok > Configurações (2000 ms se não for mudada, 500 ms no mínimo). No máximo 10 esperam; além disso, a mensagem não é enviada e a aba Chat avisa. O TikTok esconde comentários que chegam rápido demais, se repetem ou têm links, e pode limitar uma conta que envia muitos.
- Quando a extensão não está conectada, o TikTok não está ao vivo ou o TikTok recusa a mensagem (rápido demais, silenciado, comentários desligados), nada é enviado e a aba Chat diz o motivo. Uma mensagem que o TikTok aceita mas nunca mostra é dada como descartada depois de 8 segundos.
- No modo de desenvolvimento (`STREAMERZ_DEV=1`), a mensagem é guardada para `GetChatOut` em vez de enviada.

## Pin Comment

- Classe: subação
- Código: 43011
- Tipo: TikTokPinComment
- Categoria: TikTok/Chat
- Requisitos: envio do TikTok configurado (extensão do navegador conectada) e uma sala de live ativa

Fixa um comentário no topo do chat da LIVE do TikTok.

Observação: o site do TikTok não oferece fixar comentários (isso só existe no app do TikTok). Esta subação chama um endpoint não oficial e não verificado, e o TikTok pode recusá-la.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do comentário | `commentId` | O ID do comentário a fixar. |

### Argumentos

- `pinSuccess`: verdadeiro quando o comentário foi fixado, falso caso contrário.

## Unpin Comment

- Classe: subação
- Código: 43012
- Tipo: TikTokUnpinComment
- Categoria: TikTok/Chat
- Requisitos: envio do TikTok configurado (extensão do navegador conectada) e uma sala de live ativa

Desafixa o comentário fixado atualmente no chat da LIVE do TikTok.

Observação: o site do TikTok não oferece desafixar comentários (fixar só existe no app do TikTok). Esta subação chama um endpoint não oficial e não verificado, e o TikTok pode recusá-la.

### Campos

Nenhum.

### Argumentos

- `unpinSuccess`: verdadeiro quando o comentário fixado foi removido, falso caso contrário.
