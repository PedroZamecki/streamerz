# YouTube / Broadcast (gatilhos)

Eventos sobre a transmissão ao vivo do YouTube: quando começa e termina, e quando o Streamerz começa ou para de acompanhar o canal.

## Broadcast Started

- Classe: gatilho
- Código: 4001
- Tipo: YouTubeBroadcastStarted
- Categoria: YouTube/Broadcast
- Requisitos: um canal ou vídeo do YouTube definido. Um login no YouTube acrescenta o título e os outros detalhes.

Dispara quando o Streamerz encontra uma transmissão ao vivo no canal do YouTube e começa a ler o chat dela.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `broadcastId` | O ID do vídeo da transmissão. |
| `broadcast.id` | O mesmo ID de vídeo. |
| `broadcast.title`, `broadcast.description`, `broadcast.publishedAt`, `broadcast.defaultLanguage`, `broadcast.defaultAudioLanguage`, `broadcast.privacy`, `broadcast.status` | Os detalhes do vídeo vindos da YouTube Data API. |
| `broadcast.tags` | As tags, separadas por vírgulas. |
| `broadcastUserProfileImage` | A miniatura do canal. |

### Quando

O Streamerz procura uma transmissão ao vivo a cada minuto enquanto o canal está fora do ar, ou a cada 5 segundos enquanto uma live está começando. Dispara uma vez quando o chat de uma transmissão ao vivo é encontrado. Depois que essa transmissão termina, pode disparar de novo para a próxima.

### Observações

- Os detalhes `broadcast.*` e `broadcastUserProfileImage` precisam de um login no YouTube. Sem ele, só `broadcastId` e `broadcast.id` são definidos.

## Broadcast Ended

- Classe: gatilho
- Código: 4002
- Tipo: YouTubeBroadcastEnded
- Categoria: YouTube/Broadcast
- Requisitos: um canal ou vídeo do YouTube definido.

Dispara quando o Streamerz vê que a transmissão ao vivo terminou e volta a esperar a próxima.

### Campos

Nenhum.

### Argumentos

Os mesmos argumentos `broadcast.*` e `broadcastId` que Broadcast Started tinha.

### Quando

Uma vez, quando se vê que a live terminou. Só dispara para uma transmissão que o Streamerz começou a ler nesta sessão.

### Observações

- Nada dispara se nenhuma transmissão foi iniciada nesta sessão.

## Broadcast Updated

- Classe: gatilho
- Código: 4013
- Tipo: YouTubeBroadcastUpdated
- Categoria: YouTube/Broadcast
- Requisitos: nada (ainda não implementado).

O Streamerz ainda não dispara isto.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Nunca. O Streamerz ainda não o dispara.

### Observações

- O Streamerz ainda não dispara isto.

## Broadcast Monitoring Started

- Classe: gatilho
- Código: 4019
- Tipo: YouTubeBroadcastMonitoringStarted
- Categoria: YouTube/Broadcast
- Requisitos: um canal ou vídeo do YouTube definido.

Dispara quando o Streamerz começa a observar o canal do YouTube em busca de transmissões ao vivo.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Quando a conexão do YouTube começa a observar o canal. Isso acontece antes de qualquer transmissão estar no ar.

### Observações

- Nada é enviado junto. Use Broadcast Started para agir em uma live.

## Broadcast Monitoring Ended

- Classe: gatilho
- Código: 4020
- Tipo: YouTubeBroadcastMonitoringEnded
- Categoria: YouTube/Broadcast
- Requisitos: um canal ou vídeo do YouTube definido.

Dispara quando o Streamerz para de observar o canal do YouTube.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Quando a conexão do YouTube é desligada enquanto observava o canal.

### Observações

- Nada é enviado junto.

## Broadcast Added

- Classe: gatilho
- Código: 4021
- Tipo: YouTubeBroadcastAdded
- Categoria: YouTube/Broadcast
- Requisitos: nada (ainda não implementado).

O Streamerz ainda não dispara isto.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Nunca. O Streamerz ainda não o dispara.

### Observações

- O Streamerz ainda não dispara isto.

## Broadcast Removed

- Classe: gatilho
- Código: 4022
- Tipo: YouTubeBroadcastRemoved
- Categoria: YouTube/Broadcast
- Requisitos: nada (ainda não implementado).

O Streamerz ainda não dispara isto.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Nunca. O Streamerz ainda não o dispara.

### Observações

- O Streamerz ainda não dispara isto.
