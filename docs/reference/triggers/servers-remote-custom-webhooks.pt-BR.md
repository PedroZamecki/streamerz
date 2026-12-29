# Servers & Remote / Custom Webhooks (gatilhos)

Gatilhos para webhooks personalizados recebidos de fora do Streamerz.

## Streamer Bot Custom Webook

- Classe: gatilho
- Código: 34001
- Tipo: StreamerBotCustomWebook
- Categoria: Servers/Custom Webhooks
- Requisitos: o servidor HTTP ligado (página Servidores)

Inicia as ações dele quando algo faz um POST no servidor HTTP do Streamerz em `/webhooks/<name>` (qualquer site que
envie webhooks, pelo seu próprio túnel quando vier da internet).

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do webhook | `webhookName` | Só este webhook (maiúsculas não importam). Vazio: qualquer um. |

### Argumentos

- `webhook.name`: o nome no endereço.
- `webhook.body`: o corpo como texto.
- Os valores de um corpo JSON, achatados sob `data` (`data.user.name`, `data.items[0]`).
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource` (`webhook`).

### Quando

A cada POST em `/webhooks/<name>`; ele responde 200.

### Observações

- Uma extensão do Streamerz: os Custom Webhooks do próprio Streamer.bot são criados no site dele (um benefício para apoiadores)
  e encaminhados ao app; o site e a nuvem não fazem parte do Streamerz. O código e o nome do gatilho dele
  são reaproveitados para que o gatilho se leia igual.
- O servidor HTTP vem desligado e recusa origens de navegador que não estejam permitidas (página Servidores).
