# Inputs & MIDI / Hotkeys & Mouse (gatilhos)

Gatilhos para atalhos de teclado e cliques do mouse, qualquer que seja o programa em foco.

## Input Key Press

- Classe: gatilho
- Código: 16001
- Tipo: InputKeyPress
- Categoria: Inputs & MIDI/Hotkeys & Mouse
- Requisitos: no Windows e no X11, nada. No Wayland, o portal de atalhos globais do ambiente gráfico (o KDE e o GNOME pedem autorização para o atalho; no Hyprland o Streamerz o registra); sem o portal, permitir que o Streamerz leia os teclados

Dispara quando a combinação de teclas é pressionada, qualquer que seja o programa em foco. Clique no botão do teclado e pressione a combinação. Esc cancela a gravação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Teclas | `keyCode` | Grave o atalho ou use a lista para escolhê-lo à mão. Ctrl, Alt, Shift e Win ficam em `modifierMask`. Limpar desativa um atalho salvo. |

### Argumentos

- `key`: o código da tecla.
- `modifier`: a máscara dos modificadores.
- `hasCtrl`: verdadeiro quando Ctrl está pressionado.
- `hasAlt`: verdadeiro quando Alt está pressionado.
- `hasShift`: verdadeiro quando Shift está pressionado.

### Quando

Quando a combinação é pressionada e os modificadores coincidem exatamente. O Streamerz só ouve o teclado enquanto uma ação ativa usa um gatilho Key Press.

### Observações

- No X11, o Streamerz recebe a combinação do servidor X. Não há nada a configurar.
- No Wayland, o Streamerz pede a combinação ao portal de atalhos globais do ambiente. O KDE e o GNOME pedem sua autorização.
- No Hyprland, o Streamerz registra o atalho pelo socket do Hyprland enquanto está aberto e o remove ao sair. Os outros programas continuam recebendo as teclas.
- Em um ambiente Wayland sem o portal (sway, GNOME antigo), o formulário do gatilho oferece deixar o Streamerz ler os teclados. Isso deixa qualquer programa que você execute lê-los também, então só permita se precisar de atalhos ali.

## Input Mouse Click

- Classe: gatilho
- Código: 16002
- Tipo: InputMouseClick
- Categoria: Inputs & MIDI/Hotkeys & Mouse
- Requisitos: no Windows e no X11, nada. No Wayland, permitir que o Streamerz leia os mouses (o botão Permitir do gatilho, uma vez)

Dispara em um clique do mouse em qualquer lugar da tela.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Botão | `button` | Próprio do Streamerz: o botão que dispara (0 ou em branco: qualquer um). |

### Argumentos

- `mouse.button`: o botão. `1` esquerdo, `2` direito, `3` do meio, `4` voltar, `5` avançar.
- `mouse.clicks`: o número de cliques seguidos (2 para um clique duplo).
- `mouse.x`: a posição x na tela.
- `mouse.y`: a posição y na tela.

### Quando

Quando um botão do mouse é clicado. O Streamerz só ouve os cliques enquanto uma ação ativa usa um gatilho Mouse Click.

### Observações

- No X11, os cliques vêm do servidor X. Não há nada a configurar.
- O Wayland não dá a nenhum programa os cliques feitos em outras janelas, então o Streamerz lê os mouses. Permitir (no formulário do gatilho) pede sua senha uma vez e cria `/etc/udev/rules.d/70-streamerz-mice.rules`, que deixa a pessoa no computador ler mouses e touchpads. Os teclados continuam fechados. Remover acesso apaga a regra.
- No Wayland, a posição vem do Hyprland. Os outros ambientes não a compartilham, então `mouse.x` e `mouse.y` são 0. Os toques do touchpad não são vistos, só os cliques físicos.
- No Windows, programas rodando como administrador ficam com os cliques deles, a menos que o Streamerz também rode como administrador.
