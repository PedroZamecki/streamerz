# Kick / Chat (subações)

Envia mensagens para o chat da Kick e responde a uma mensagem.

## Send Message to Channel

- Classe: subação
- Código: 35001
- Tipo: KickSendMessage
- Categoria: Kick/Chat
- Requisitos: um login na Kick: a conta do bot quando Usar a conta do bot está ligado, senão a conta do streamer

Envia uma mensagem ao chat da Kick, como streamer ou como a conta do bot. Variáveis como `%user%` do texto são preenchidas primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Mensagem | `text` | O texto a enviar. |
| Usar a conta do bot | `useBot` | Ligado: a conta do bot envia. Desligado: o streamer envia. |
| Usar o streamer se o bot não puder | `fallback` | Ligado: se a conta escolhida não está conectada, a outra envia. |

### Argumentos

Nenhum valor definido.

### Observações

- Desligado por padrão, então a conta do streamer envia a mensagem, a menos que Usar a conta do bot esteja ligado.

## Reply To Message

- Classe: subação
- Código: 35002
- Tipo: KickReplyToMessage
- Categoria: Kick/Chat
- Requisitos: um login na Kick: a conta do bot quando Usar a conta do bot está ligado, senão a conta do streamer

Responde a uma mensagem do chat da Kick pelo ID dela. As variáveis são preenchidas primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Mensagem | `text` | O texto da resposta. |
| Usar a conta do bot | `useBot` | Ligado: a conta do bot envia a resposta. Desligado: o streamer envia. |
| Usar o streamer se o bot não puder | `fallback` | Ligado: se a conta escolhida não está conectada, a outra envia a resposta. |
| ID da mensagem a responder | `replyId` | O ID da mensagem de chat a responder. |

### Argumentos

Nenhum valor definido.

### Observações

- A outra conta é usada quando a escolhida não está conectada, como em Send Message to Channel.
