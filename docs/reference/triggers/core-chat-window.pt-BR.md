# Core / Chat Window (gatilhos)

Gatilhos para as ações usadas na janela de chat multiplataforma.

## Chat Window Action

- Classe: gatilho
- Código: 705
- Tipo: ChatWindowAction
- Categoria: Core/Chat Window
- Requisitos: nada

Inicia uma ação quando uma ação da janela de chat é usada. O nome da ação filtra quais correspondem. Um nome vazio corresponde a qualquer uma.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome da ação | `actionName` | O nome da ação. Vazio corresponde a qualquer ação. |

### Argumentos

Nenhum ainda (veja Observações).

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.
- O código que vai dispará-lo define `platform`, `user`, `userId`, `text`, `messageId` e `actionName`.
