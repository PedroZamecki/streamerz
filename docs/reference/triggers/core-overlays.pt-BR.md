# Core / Overlays (gatilhos)

Gatilhos para overlays. Veja [Overlays](../../OVERLAYS.pt-BR.md). Só no Streamerz: o Streamer.bot não os tem.

## Overlay Control Changed

- Classe: gatilho
- Código: 99881
- Tipo: OverlayControlChanged
- Categoria: Core/Overlays
- Requisitos: um overlay com controles ao vivo (`meta.template.controls`)

Dispara quando um controle ao vivo de um overlay é definido: pela aba Ao vivo, pelo painel, por uma ação, por uma página dele ou por um assistente.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Overlay | `overlay` | Só este overlay (vazio: qualquer um). |
| Controle | `control` | Só este controle (vazio: qualquer um). |

### Argumentos

- `overlay`: o nome do overlay.
- `control`: o nome do controle.
- `value`: o que ele guarda agora (um botão: quando foi pressionado, em milissegundos desde 1970).
- `old`: o que guardava antes (vazio para um botão).
- `from`: quem definiu: `window`, `dock`, `action`, `page` ou `mcp`.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que um controle é definido, mesmo com o valor que já tinha.

### Observações

- Set Overlay Control em uma ação que este gatilho roda não o dispara de novo.

## Chat flutuante alterado

- Classe: gatilho
- Código: 99882
- Tipo: FloatingChatChanged
- Categoria: Core/Overlays

### Quando

Dispara quando a janela, a bandeja, o atalho ou uma requisição muda a visibilidade, a trava ou o visual.
Uma ação pode mudar essas coisas sem iniciar outra ação.

### Campos

Nenhum.

### Argumentos

- `floatingChatVisible` diz se o usuário ligou o chat flutuante.
- `floatingChatLocked` diz se os cliques atravessam.
- `floatingChatLook` é default, compact ou bubble.

## Janela flutuante alterada

- Classe: gatilho
- Código: 99886
- Tipo: FloatingWindowChanged
- Categoria: Core/Overlays

### Quando

Dispara quando as configurações de uma janela flutuante mudam na página dela, na barra própria, por um atalho ou por uma requisição.
Uma ação pode mudar essas coisas sem iniciar outra ação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome | `window` | O nome ou o ID da janela. Vazio significa qualquer uma. |

### Argumentos

- `floatingWindowId` é o ID da janela. O do chat original é `chat`.
- `floatingWindowName` é o nome dela.
- `floatingWindowVisible` diz se ela está ligada.
- `floatingWindowLocked` diz se os cliques atravessam.
- `floatingWindowContent` é chat, events, text, web ou overlay.
