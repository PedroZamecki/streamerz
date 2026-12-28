# OBS Studio / Replay (subações)

O replay buffer do OBS Studio.

## Set Replay Buffer State

- Classe: subação
- Código: 321
- Tipo: Set Replay Buffer State
- Categoria: OBS Studio/Replay
- Requisitos: uma conexão com o OBS Studio (vazio: a que estiver no ar)

Inicia, para, salva ou alterna o replay buffer no OBS.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão com o OBS que esteja no ar. |
| Estado | `state` | Iniciar, Parar, Salvar ou Alternar, guardado de 0 a 3. |

### Argumentos

Nenhum valor definido.

### Observações
