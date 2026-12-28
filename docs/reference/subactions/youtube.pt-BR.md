# YouTube (subações)

Subações que publicam em uma live do YouTube e mudam o título e a descrição dela. Um campo Transmissão em branco significa a live que o Streamerz está lendo.

## Send Message to Channel

- Classe: subação
- Código: 4001
- Tipo: YouTubeMessage
- Categoria: YouTube
- Requisitos: um login no YouTube (o streamer, ou o bot quando Usar a conta do bot está ligado)

Publica uma mensagem no chat ao vivo da live. Variáveis como `%user%` do texto são preenchidas primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | O ID de vídeo da live. Deixe vazio para a live que o Streamerz está lendo. |
| Mensagem | `text` | O texto a publicar. |
| Usar a conta do bot | `useBot` | Ligado: a conta do bot publica. Desligado: o streamer publica. |
| Usar o streamer se o bot não puder | `fallback` | Ligado: quando a conta escolhida não está conectada, a outra publica. |

### Argumentos

Nenhum valor definido.

### Observações

- Sem Transmissão, o Streamerz usa a live que está lendo. Nada é enviado enquanto nenhuma live está no ar.

## Set Title

- Classe: subação
- Código: 4002
- Tipo: YouTubeSetTitle
- Categoria: YouTube
- Requisitos: um login no YouTube (o streamer)

Muda o título do vídeo da live.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | O ID de vídeo da live. Deixe vazio para a live que o Streamerz está lendo. |
| Título | `title` | O novo título. |

### Argumentos

Nenhum valor definido.

### Observações

- O YouTube substitui todos os dados do vídeo em uma atualização, então o Streamerz os lê primeiro e devolve o resto sem mudar.

## Set Description

- Classe: subação
- Código: 4003
- Tipo: YouTubeSetDescription
- Categoria: YouTube
- Requisitos: um login no YouTube (o streamer)

Muda a descrição do vídeo da live.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | O ID de vídeo da live. Deixe vazio para a live que o Streamerz está lendo. |
| Descrição | `description` | A nova descrição. |

### Argumentos

Nenhum valor definido.

### Observações

- O YouTube substitui todos os dados do vídeo em uma atualização, então o Streamerz os lê primeiro e devolve o resto sem mudar.

## Set Title and Description

- Classe: subação
- Código: 4004
- Tipo: YouTubeSetTitleAndDescription
- Categoria: YouTube
- Requisitos: um login no YouTube (o streamer)

Muda o título e a descrição do vídeo da live em uma atualização.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | O ID de vídeo da live. Deixe vazio para a live que o Streamerz está lendo. |
| Título | `title` | O novo título. |
| Descrição | `description` | A nova descrição. |

### Argumentos

Nenhum valor definido.

### Observações

- O YouTube substitui todos os dados do vídeo em uma atualização, então o Streamerz os lê primeiro e devolve o resto sem mudar.

## Set Thumbnail

- Classe: subação
- Código: 4013
- Tipo: YouTubeSetThumbnail
- Categoria: YouTube
- Requisitos: um login de streamer no YouTube

Envia uma miniatura personalizada para o vídeo da transmissão.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | O ID de vídeo da live. Deixe vazio para a live que o Streamerz está lendo. |
| Caminho do arquivo | `file` | Caminho absoluto da imagem da miniatura (JPG ou PNG, até 2 MB). |

### Argumentos

- `thumbnailSuccess`: verdadeiro quando a miniatura foi enviada, falso em caso de erro.

### Observações

- A imagem precisa ter menos de 2 MB.

## Run Commercial

- Classe: subação
- Código: 4014
- Tipo: YouTubeRunCommercial
- Categoria: YouTube
- Requisitos: um login de streamer no YouTube

Insere um ponto de intervalo comercial na transmissão ao vivo do YouTube.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | O ID de vídeo da live. Deixe vazio para a live que o Streamerz está lendo. |
| Duração (segundos) | `duration` | A duração do intervalo comercial em segundos. O padrão é 30. |

### Argumentos

- `commercialSuccess`: verdadeiro quando o ponto de comercial foi aceito, falso caso contrário.
