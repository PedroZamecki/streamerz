# YouTube / Moderation (gatilhos)

Ações de moderação no chat ao vivo do YouTube.

## User Banned

- Classe: gatilho
- Código: 4005
- Tipo: YouTubeUserBanned
- Categoria: YouTube/Moderation
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando as mensagens de um espectador são removidas do chat ao vivo do YouTube, que é como um banimento aparece no chat.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `userId`, `userType` | O ID do espectador, e `youtube`. |
| `banType` | Sempre `unknown`. |
| `user`, `userName` | O nome do espectador, quando a pessoa escreveu no chat nesta sessão. |
| `broadcastId`, `broadcast.*` | A transmissão ao vivo, como Broadcast Started a define. |

### Quando

Quando a página do chat informa que todas as mensagens de um espectador foram removidas.

### Observações

- A página do chat não diz se o espectador foi banido ou levou um castigo, então `banType` é sempre `unknown`, e a remoção também pode vir de um castigo.
- `user` e `userName` só são definidos se o Streamerz viu uma mensagem desse espectador nesta sessão.
