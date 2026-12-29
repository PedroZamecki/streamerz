# Integrations / Discord (subações)

Publica mensagens em canais do Discord por um webhook.

## Basic Webhook

- Classe: subação
- Código: 7001
- Tipo: DiscordBasicWebhook
- Categoria: Integrations/Discord
- Requisitos: uma URL de webhook do Discord (definida na ação)

Publica uma mensagem em um canal do Discord por uma URL de webhook. O conteúdo, o nome de usuário, o avatar e a URL da imagem são preenchidos com variáveis primeiro (como `%user%`). Uma URL de imagem é enviada como embed.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome | `name` | Texto. |
| Nome de usuário | `username` | Texto. O nome com que a mensagem aparece. |
| URL do webhook | `webhookUrl` | Texto. O webhook do Discord onde publicar. |
| Conteúdo | `content` | Texto, com várias linhas. O texto da mensagem. |
| URL da imagem | `image` | Texto. Enviado como imagem na mensagem. |
| URL do avatar | `avatar` | Texto. A foto que a mensagem usa. |
| Ler em voz alta | `textToSpeech` | Ligado ou desligado. O Discord lê a mensagem em voz alta. |

### Argumentos

- `messageId`: o ID da mensagem do Discord publicada. Só é definido quando a publicação funciona.

### Observações

- O campo `name` é guardado na ação, mas não é enviado ao Discord.
- Sem uma URL de webhook, nada é publicado, e o erro vai para o registro.
- Uma publicação que falha é registrada como erro. As subações seguintes continuam rodando.

## Rich Embed Webhook

- Classe: subação
- Código: 99740
- Tipo: DiscordEmbedWebhook
- Categoria: Integrations/Discord
- Requisitos: nada: o endereço do webhook é a chave

Publica uma mensagem em um canal do Discord com um embed: título, texto, cor, imagem, campos e rodapé. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| URL do webhook | `webhookUrl` | O webhook do Discord onde publicar. As variáveis são preenchidas primeiro. |
| Nome que aparece | `username` | O nome com que a mensagem aparece. Opcional. |
| URL da imagem de perfil | `avatar` | A foto que a mensagem usa. Opcional. |
| Mensagem | `content` | O texto acima do embed. Opcional. |
| Título | `title` | O título do embed (até 256 caracteres). |
| Descrição | `description` | O texto do embed (até 4096 caracteres). |
| Cor | `color` | A cor da barra lateral do embed, escolhida. |
| Link do título | `url` | Para onde o título leva. |
| Autor | `author` | Uma linha acima do título. |
| Rodapé | `footer` | Uma linha no fim. |
| URL da imagem grande | `image` | Uma imagem grande, pelo endereço dela. |
| URL da imagem pequena | `thumbnail` | Uma imagem pequena ao lado, pelo endereço dela. |
| Campos (Nome=valor) | `fields` | Linhas Nome=valor: até 25 caixinhas com cabeçalho. Uma linha com valor vazio fica de fora. |
| Campos lado a lado | `inlineFields` | Ligado: os campos ficam lado a lado. |
| Mostrar a hora | `timestamp` | Ligado: o embed mostra a hora em que foi publicado. |
| ID do tópico | `threadId` | Um tópico onde publicar (o ID dele). Vazio: o canal. |
| Nome do post (canal de fórum) | `threadName` | Em um canal de fórum: o nome da publicação que isto inicia. |

### Argumentos

- `messageId`: a mensagem publicada.
- `discordChannelId`: o canal dela.

### Observações

- Os limites do Discord são aplicados: texto mais longo é cortado, e vão no máximo 25 campos.
- Variáveis como `%user%` são preenchidas em todos os campos primeiro.

## Edit Message

- Classe: subação
- Código: 99741
- Tipo: DiscordEditMessage
- Categoria: Integrations/Discord
- Requisitos: nada: o endereço do webhook é a chave

Muda uma mensagem que um webhook publicou: o texto, o embed ou os dois. Só o que é informado muda. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| URL do webhook | `webhookUrl` | O webhook do Discord onde publicar. As variáveis são preenchidas primeiro. |
| Mensagem | `messageId` | A mensagem: a que um `Rich Embed Webhook` ou um Basic Webhook acabou de publicar (`%messageId%`), ou o ID dela. |
| ID do tópico | `threadId` | Um tópico onde publicar (o ID dele). Vazio: o canal. |
| Mensagem | `content` | O texto acima do embed. Opcional. |
| Título | `title` | O título do embed (até 256 caracteres). |
| Descrição | `description` | O texto do embed (até 4096 caracteres). |
| Cor | `color` | A cor da barra lateral do embed, escolhida. |
| Link do título | `url` | Para onde o título leva. |
| Autor | `author` | Uma linha acima do título. |
| Rodapé | `footer` | Uma linha no fim. |
| URL da imagem grande | `image` | Uma imagem grande, pelo endereço dela. |
| URL da imagem pequena | `thumbnail` | Uma imagem pequena ao lado, pelo endereço dela. |
| Campos (Nome=valor) | `fields` | Linhas Nome=valor: até 25 caixinhas com cabeçalho. Uma linha com valor vazio fica de fora. |
| Campos lado a lado | `inlineFields` | Ligado: os campos ficam lado a lado. |

### Argumentos

Nenhum valor definido.

### Observações

- Use para manter uma mensagem de música atual ou de status em dia, em vez de publicar uma nova a cada vez.

## Delete Message

- Classe: subação
- Código: 99742
- Tipo: DiscordDeleteMessage
- Categoria: Integrations/Discord
- Requisitos: nada: o endereço do webhook é a chave

Apaga uma mensagem que um webhook publicou. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| URL do webhook | `webhookUrl` | O webhook do Discord onde publicar. As variáveis são preenchidas primeiro. |
| Mensagem | `messageId` | A mensagem: a que um `Rich Embed Webhook` ou um Basic Webhook acabou de publicar (`%messageId%`), ou o ID dela. |
| ID do tópico | `threadId` | Um tópico onde publicar (o ID dele). Vazio: o canal. |

### Argumentos

Nenhum valor definido.

## Upload File

- Classe: subação
- Código: 99743
- Tipo: DiscordUploadFile
- Categoria: Integrations/Discord
- Requisitos: nada: o endereço do webhook é a chave

Publica um arquivo (uma captura de tela, um replay) em um canal do Discord, com uma mensagem. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| URL do webhook | `webhookUrl` | O webhook do Discord onde publicar. As variáveis são preenchidas primeiro. |
| Arquivo | `file` | O caminho do arquivo a enviar (até 25 MB). |
| Nome a mostrar | `fileName` | O nome mostrado para ele. Vazio: o do próprio arquivo. |
| Mensagem | `content` | O texto acima do embed. Opcional. |
| Nome que aparece | `username` | O nome com que a mensagem aparece. Opcional. |
| URL da imagem de perfil | `avatar` | A foto que a mensagem usa. Opcional. |
| ID do tópico | `threadId` | Um tópico onde publicar (o ID dele). Vazio: o canal. |

### Argumentos

- `messageId`: a mensagem publicada.

### Observações

- O Discord aceita até 25 MB aqui; um arquivo maior é recusado, com uma linha no registro.
