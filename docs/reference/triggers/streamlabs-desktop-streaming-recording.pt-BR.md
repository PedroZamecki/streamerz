# Streamlabs Desktop / Streaming & Recording (gatilhos)

Gatilhos para transmissão e gravação no Streamlabs Desktop: quando começam e quando param.

## Streaming Started

- Classe: gatilho
- Código: 22004
- Tipo: StreamlabsDesktopStreamingStarted
- Categoria: Streamlabs Desktop/Streaming & Recording
- Requisitos: uma conexão com o Streamlabs Desktop configurada no Streamerz (host, porta e token)

Dispara quando o Streamlabs Desktop começa a transmitir.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (nenhuma: qualquer) | `sdId` | O ID da conexão a corresponder. Vazio (ou o ID só de zeros) corresponde a qualquer conexão. |

### Argumentos

- `sd.id`: o ID da conexão.
- `sd.name`: o nome da conexão.
- `sd.host`: o host que a conexão usa.

### Quando

Quando o Streamlabs Desktop informa que a transmissão está começando.

### Observações

- O Streamerz também anota a hora de início, e verifica o YouTube e o TikTok mais rápido por cerca de 90 segundos depois disso.

## Streaming Stopped

- Classe: gatilho
- Código: 22005
- Tipo: StreamlabsDesktopStreamingStopped
- Categoria: Streamlabs Desktop/Streaming & Recording
- Requisitos: uma conexão com o Streamlabs Desktop configurada no Streamerz (host, porta e token)

Dispara quando o Streamlabs Desktop para de transmitir.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (nenhuma: qualquer) | `sdId` | O ID da conexão a corresponder. Vazio (ou o ID só de zeros) corresponde a qualquer conexão. |

### Argumentos

- `sd.id`: o ID da conexão.
- `sd.name`: o nome da conexão.
- `sd.host`: o host que a conexão usa.

### Quando

Quando o Streamlabs Desktop informa que a transmissão está terminando.

### Observações

Nenhum.

## Recording Started

- Classe: gatilho
- Código: 22006
- Tipo: StreamlabsDesktopRecordingStarted
- Categoria: Streamlabs Desktop/Streaming & Recording
- Requisitos: uma conexão com o Streamlabs Desktop configurada no Streamerz (host, porta e token)

Dispara quando o Streamlabs Desktop começa a gravar.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (nenhuma: qualquer) | `sdId` | O ID da conexão a corresponder. Vazio (ou o ID só de zeros) corresponde a qualquer conexão. |

### Argumentos

- `sd.id`: o ID da conexão.
- `sd.name`: o nome da conexão.
- `sd.host`: o host que a conexão usa.

### Quando

Quando o Streamlabs Desktop informa que a gravação começou.

### Observações

Nenhum.

## Recording Stopped

- Classe: gatilho
- Código: 22007
- Tipo: StreamlabsDesktopRecordingStopped
- Categoria: Streamlabs Desktop/Streaming & Recording
- Requisitos: uma conexão com o Streamlabs Desktop configurada no Streamerz (host, porta e token)

Dispara quando o Streamlabs Desktop para de gravar.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (nenhuma: qualquer) | `sdId` | O ID da conexão a corresponder. Vazio (ou o ID só de zeros) corresponde a qualquer conexão. |

### Argumentos

- `sd.id`: o ID da conexão.
- `sd.name`: o nome da conexão.
- `sd.host`: o host que a conexão usa.

### Quando

Quando o Streamlabs Desktop informa que a gravação está parando.

### Observações

Nenhum.
