# Twitch / Clips (subações)

Clipes da Twitch: consultar um clipe pelo ID.

## Get Clip Download Urls

- Classe: subação
- Código: 573
- Tipo: TwitchGetClipDownloadUrls
- Categoria: Twitch/Clips
- Requisitos: um login na Twitch (qualquer papel)

Consulta um clipe na Twitch pelo ID.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do clipe | `clipId` | O ID do clipe. As variáveis são preenchidas primeiro. |

### Argumentos

Quando o clipe é encontrado:

- `clipUrl`: o link da página do clipe na Twitch.
- `clipThumbnailUrl`: o link da miniatura do clipe.

### Observações

- O nome fala em URLs de download, mas a subação só entrega o link da página do clipe e a miniatura. Ela não entrega um arquivo de vídeo direto.
- Quando o clipe não é encontrado, nenhum argumento é acrescentado.

## Get Clips for Target

- Classe: subação
- Código: 99514
- Tipo: TwitchGetClipsForTarget
- Categoria: Twitch/Clips
- Requisitos: um login na Twitch

Escolhe um dos clipes de um canal: aleatório, o mais novo ou o mais visto. Feito para shoutouts que tocam um clipe. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Canal | `userLogin` | O canal: por padrão o alvo (`%targetUserName%`, como Get User Info for Target o define), ou qualquer nome. |
| Qual clipe | `pick` | Qual: um aleatório, o mais novo ou o mais visto. |
| Só clipes em destaque | `featured` | Ligado: só os clipes que o canal destaca. |
| Dos últimos dias | `days` | Só clipes feitos nos últimos dias. 0: qualquer data. |

### Argumentos

- `clipFound`: verdadeiro quando o canal tem um clipe que serve.
- `clipCount`: quantos clipes foram olhados (até 100).
- `clipId`, `clipUrl`, `clipEmbedUrl`, `clipTitle`, `clipViewCount`, `clipCreatedAt`, `clipDuration`, `clipCreatorName`, `clipGameId`, `clipThumbnailUrl`: o clipe escolhido.
