# Streamlabs Desktop (subações)

Transmissão e gravação no Streamlabs Desktop. Rodam em uma conexão com o Streamlabs Desktop. Conexão vazia usa a padrão, ou a primeira quando nenhuma é a padrão.

## Streaming

- Classe: subação
- Código: 404
- Tipo: Streaming
- Categoria: Streamlabs Desktop
- Requisitos: uma conexão com o Streamlabs Desktop

Inicia ou para a transmissão.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Estado | `state` | 0 Parar, 1 Iniciar. |

### Argumentos

Nenhum valor definido.

### Observações

- Nada acontece quando a transmissão já está nesse estado.

## Recording

- Classe: subação
- Código: 415
- Tipo: Recording
- Categoria: Streamlabs Desktop
- Requisitos: uma conexão com o Streamlabs Desktop

Inicia ou para a gravação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Estado | `state` | 0 Iniciar, 1 Parar, 2 Pausar, 3 Retomar. |

### Argumentos

Nenhum valor definido.

### Observações

- Pausar e Retomar não fazem nada. O Streamlabs Desktop não pausa uma gravação.
- Nada acontece quando a gravação já está no estado pedido.
