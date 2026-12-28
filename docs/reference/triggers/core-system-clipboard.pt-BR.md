# Core / System & Clipboard (gatilhos)

Gatilhos sobre o próprio sistema, como a área de transferência.

## Clipboard Changed

- Classe: gatilho
- Código: 42001
- Tipo: SystemClipboardChanged
- Categoria: Core/System
- Requisitos: nada

Inicia as ações dele quando algo é copiado.

### Campos

Nenhum.

### Argumentos

- `formats.count` e `formats.0`..: o que a área de transferência contém (`Text`, `UnicodeText`, `System.String`
  para texto; `Bitmap` para uma imagem).
- `containsText`, `containsImage`, `containsAudio`.
- `clipboard.text`: o texto, quando há.
- `error`: falso.
- Além de `triggerId`, `triggerName`, `triggerCategory` (`Core/System`) e `eventSource` (`system`).

### Quando

Quando a área de transferência muda, enquanto uma ação ativa usa este gatilho (senão, nada ouve).

### Observações

- Windows e X11 sempre avisam. No Wayland, o sistema só avisa o app em foco, então ele só dispara enquanto
  a janela do Streamerz está em foco.
