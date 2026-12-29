# Streamlabs Desktop / Connection (gatilhos)

Gatilhos para a conexão entre o Streamerz e o Streamlabs Desktop: quando ela sobe e quando cai.

## Connected

- Classe: gatilho
- Código: 22001
- Tipo: StreamlabsDesktopConnected
- Categoria: Streamlabs Desktop/Connection
- Requisitos: uma conexão com o Streamlabs Desktop configurada no Streamerz (host, porta e token)

Dispara quando o Streamerz está conectado ao Streamlabs Desktop e o Streamlabs aceitou o token.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (nenhuma: qualquer) | `sdId` | O ID da conexão a corresponder. Vazio (ou o ID só de zeros) corresponde a qualquer conexão. |

### Argumentos

- `sd.id`: o ID da conexão.
- `sd.name`: o nome da conexão.
- `sd.host`: o host que a conexão usa.

### Quando

Quando uma conexão com o Streamlabs Desktop está de pé, logo depois que o Streamlabs aceita o token.

### Observações

- Uma conexão começa quando está definida para conectar ao iniciar, ou quando você a conecta à mão.

## Disconnected

- Classe: gatilho
- Código: 22002
- Tipo: StreamlabsDesktopDisconnected
- Categoria: Streamlabs Desktop/Connection
- Requisitos: uma conexão com o Streamlabs Desktop configurada no Streamerz (host, porta e token)

Dispara quando uma conexão com o Streamlabs Desktop que estava de pé cai.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (nenhuma: qualquer) | `sdId` | O ID da conexão a corresponder. Vazio (ou o ID só de zeros) corresponde a qualquer conexão. |

### Argumentos

- `sd.id`: o ID da conexão.
- `sd.name`: o nome da conexão.
- `sd.host`: o host que a conexão usa.

### Quando

Quando uma conexão que estava de pé cai, ou quando você a desconecta no Streamerz. Uma conexão que nunca subiu não o dispara.

### Observações

- Com reconectar ligado, o Streamerz tenta de novo após o intervalo da conexão. Cada queda dispara este gatilho uma vez.
