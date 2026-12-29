# Core / System (subações)

Subações que executam programas e pressionam teclas no computador e mostram notificações.

## Run a Program

- Classe: subação
- Código: 6
- Tipo: RunExecutable
- Categoria: Core/System
- Requisitos: nada

Executa um programa com argumentos.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Comando | `command` | O programa a executar. |
| Argumentos | `arguments` | Os argumentos. No Linux, espaços os separam e aspas duplas agrupam palavras. |
| Pasta de trabalho | `workingDir` | A pasta em que executar. Vazio usa a pasta do programa. |
| Esperar pela saída (s) | `waitForExit` | Quantos segundos esperar o programa terminar. 0 o executa e segue em frente. |
| Ambiente (NOME=valor) | `envVars` | Variáveis de ambiente extras para o programa. |

### Argumentos

- O programa recebe os argumentos da ação como JSON na entrada padrão.
- Com Esperar pela saída acima de 0, a saída do programa é lida depois que ele termina:
  - `outputCount`: o número de linhas de saída.
  - `output0`, `output1`... : cada linha de saída.
  - Um objeto JSON na saída acrescenta as chaves dele como argumentos. Linhas como `key=value` também acrescentam as chaves como argumentos.

### Observações

- No Linux, os argumentos são divididos como descrito acima. No Windows, o texto é passado ao programa como está.
- Com Esperar pela saída acima de 0, um programa que não termina a tempo é registrado como erro.

## Keyboard Press

- Classe: subação
- Código: 1012
- Tipo: KeyboardPress
- Categoria: Core/System
- Requisitos: nada

Pressiona uma tecla, com teclas modificadoras opcionais.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Tecla | `key` | Clique no botão do teclado e pressione a combinação, ou use a lista. Esc cancela a gravação. |
| Modificadores | `modifiers` | Uma soma de indicadores: 1 Alt, 2 Control, 4 Shift, 8 Windows. |

### Argumentos

Nenhum valor definido.

### Observações

- No Windows, envia a tecla e os modificadores por SendInput. A tecla precisa corresponder a um nome da lista de atalhos.
- No Linux, a simulação de teclado não foi implementada, e a ação registra um aviso.

## Toast Notification

- Classe: subação
- Código: 1024
- Tipo: ToastNotification
- Categoria: Core/System
- Requisitos: nada

Mostra uma notificação na área de trabalho: um toast no Windows, a notificação do sistema no Linux. Clicar nela dispara
Toast Activation.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do toast | `toastId` | Um ID para o toast, repassado ao Toast Activation. |
| Título | `title` | O título. |
| Texto | `text` | O texto. |
| Atribuição | `attribution` | De quem é; vazio: `Streamerz`. |
| Caminho do ícone | `iconPath` | Uma imagem mostrada com ela; vazio: o ícone do Streamerz. |

### Argumentos

Nenhum valor definido.

### Observações

- As variáveis de todos os campos são preenchidas primeiro.
- No modo de desenvolvimento (e em cenários) nada é mostrado: o registro diz o que teria aparecido.
- O Windows a mostra com o ID de aplicativo do PowerShell, como as outras notificações do Streamerz.

## Get Clipboard

- Classe: subação
- Código: 99789
- Tipo: ClipboardGet
- Categoria: Core/System
- Requisitos: no Linux, wl-clipboard (Wayland) ou xclip ou xsel (X11)

Lê o texto da área de transferência do sistema para uma variável. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Guardar o resultado em (nome da variável) | `variableName` | O nome da variável que recebe o texto. Vazio: `clipboard`. |

### Argumentos

- A variável indicada (padrão `clipboard`) guarda o texto da área de transferência, vazio quando não há texto.

## Set Clipboard

- Classe: subação
- Código: 99790
- Tipo: ClipboardSet
- Categoria: Core/System
- Requisitos: no Linux, wl-clipboard (Wayland) ou xclip ou xsel (X11)

Coloca um texto na área de transferência do sistema, pronto para colar. Variáveis como `%user%` são preenchidas primeiro. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Texto | `text` | O que copiar. |

### Argumentos

Nenhum.

### Observações

- Também funciona com a janela escondida: o Streamerz pede ao sistema, não à janela dele.

