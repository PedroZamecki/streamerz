# Vozes

O Streamerz lê texto em voz alta (texto para fala) e toca com o próprio tocador de sons, então uma voz vai para
qualquer saída, inclusive o monitor, com o próprio volume. Nada roda nem é baixado até você usar.

## Vozes do sistema

As vozes que este computador já tem, sem nada para baixar:

- **Linux**: espeak-ng, com mais de cem idiomas e sotaques (inclusive português do Brasil e de
  Portugal). O Streamerz o inicia a cada fala e ele termina junto. Quando não está instalado,
  a visão Vozes da página Sons mostra o comando para o seu sistema, como
  `sudo pacman -S espeak-ng`, `sudo apt install espeak-ng` ou `sudo dnf install espeak-ng`. No
  Flatpak, é usado o instalado no computador.
- **Windows**: as vozes de fala do sistema (Configurações, Hora e idioma, Fala); adicione mais idiomas lá.

## Vozes neurais (opcionais)

As vozes neurais locais rodam neste computador por um programa opcional separado, o `Streamerz-Voice`
(construído sobre sherpa-onnx e ONNX Runtime, licenciado como GPL-3.0-or-later porque o sherpa-onnx 1.13.8 inclui
o espeak-ng estaticamente; o Streamerz em si continua MIT e conversa com ele por stdin e stdout). Quem nunca
instala vozes neurais não paga nada em disco, RAM ou CPU.

- **Motor**: baixado quando você pede, da versão correspondente do Streamerz, e conferido com o SHA-256
  gravado no Streamerz. Clique em **Descarregar voz** a qualquer momento para parar o `Streamerz-Voice` e devolver toda a
  memória dele ao sistema, ou desligue **Manter a voz neural carregada entre falas** em **Velocidade, tom e
  volume** para ele descarregar sozinho sempre que a fila de falas esvaziar.
- **Buscar vozes** (Sons, Mostrar **Buscar vozes**): catálogo integrado (`assets/voices.json`) com vozes Piper
  int8 em 13 idiomas (inclusive português do Brasil), o pacote multilíngue Kokoro
  (54 vozes e mistura de vozes) e o Pocket TTS (clonagem de voz a partir de uma gravação curta).
- Cada item mostra o tamanho em disco, a RAM medida enquanto carregado e a licença. Vozes restritas a
  uso não comercial são marcadas com clareza antes do download, e filtros rápidos reduzem o catálogo por
  licença comercial, idioma da sua interface ou vozes instaladas.
- **Ouvir amostra** transmite uma prévia curta no dispositivo de monitor sem baixar o modelo.
- Os downloads mostram uma barra de progresso, podem ser cancelados a qualquer momento, continuam de onde pararam (`Range`),
  conferem o SHA-256 antes de descompactar e ficam em `voices/` ao lado do `streamerz.json` (nunca entram em
  backups nem exportações).

## Criar uma voz

Em **Sons**, Mostrar **Vozes**:

- **Misturar vozes** (Kokoro): combine de 2 a 4 vozes Kokoro com controles de proporção para cada uma, idioma, velocidade,
  tom e um efeito opcional. Salva na hora nas configurações.
- **De uma gravação** (Pocket TTS): escolha uma gravação WAV, MP3, OGG, M4A ou FLAC de 5 a 10 segundos de uma
  pessoa falando com clareza, ou clique em **Gravar do microfone (6s)** direto no diálogo (usa o
  `parec` do PulseAudio / PipeWire no Linux e a captura WASAPI no Windows). Você precisa confirmar que é a sua própria
  voz ou uma que você tem permissão para usar. Tudo fica neste computador; nada é enviado.
- **Efeito de voz**: salve um efeito de **Eco**, **Rádio** ou **Robô** com velocidade e tom personalizados sobre qualquer
  voz do sistema ou neural instalada.
- Toda voz personalizada pode ser ouvida antes de salvar (**Ouvir prévia**) e editada depois no lugar (**Editar**).

## A visão Vozes na página Sons

**Sons**, Mostrar **Vozes** lista todas as vozes instaladas (personalizadas, neurais e do sistema) com o motor e o
idioma. A busca filtra por nome ou idioma.

- **Falar** abre uma caixa para digitar algo e ouvir, no dispositivo de monitor ou no padrão.
- **Tornar padrão** faz dela a voz usada quando uma ação não indica nenhuma.
- **Velocidade, tom e volume** definem como toda voz fala por padrão: velocidade de 0,5 a 3 (1 é a da
  própria voz), tom de 0,5 a 1,5, volume de 0 a 100 e se uma voz neural fica carregada
  entre falas.
- **Descarregar voz** para o `Streamerz-Voice` e devolve a RAM na hora.
- **Excluir** remove do disco um modelo neural baixado ou uma voz personalizada salva.
- **Atualizar** pergunta ao sistema de novo, depois que uma voz ou o espeak-ng foi instalado.

Uma fala é gerada como um WAV, tocada como qualquer som (aparece em Tocando enquanto fala, e Parar a
interrompe) e removida depois de tocar.

## Falar a partir de ações

**Speak** (Core > Voices) diz um texto em voz alta. As falas esperam a vez: uma fila para cada saída e
uma para cada overlay, então duas falas nunca se atropelam ali. Os filtros dela deixam o chat em condição de ser
lido: pular links, nomes de emotes e comandos, limitar uma letra repetida sem parar, cortar uma mensagem longa, nunca
ler certas palavras ou certos usuários (bots) e dizer algo antes (`%user% says`). Com **Tocar em um
overlay**, as páginas abertas do overlay a tocam no lugar (o OBS a mistura com essa fonte de navegador).

| Subação | O que faz |
| --- | --- |
| Speak | Diz um texto, na vez dele; `speechDurationMs` e `speechReason` quando a ação espera |
| Speak To File | Grava a fala em um WAV (`speechFile`) |
| Stop Speaking | Para o que está sendo dito; a próxima continua |
| Clear Speech Queue | Descarta o que está esperando |
| Set Speech Paused | Pausa a fala onde está, ou a retoma |
| Set Speech Enabled | Desliga a fala (nada é dito) ou liga |
| Set User Voice | Dá a um espectador uma voz própria (a variável de usuário `ttsVoice`) |
| Get Voices | As vozes (`voices`, `voiceCount`) |

Os gatilhos **Speech Started** e **Speech Ended** rodam uma ação quando uma fala começa e termina, com
o texto, a voz, o usuário e por que terminou (`finished`, `stopped`, `skipped`, `failed`).

A visão Vozes da página Sons também pausa ou retoma a fala, limpa o que espera e para o que está sendo dito.

**Ler o chat em voz alta** (Ações, Novo a partir de modelo) já deixa pronto: `!tts <text>`, `!voice <name>` para uma
voz própria, `!skip` para moderadores e uma recompensa de pontos de canal (desligada até você escolher a recompensa no
gatilho dela), com os filtros como ajustes.

Uma página com a permissão `voice.speak` também fala: `streamerz.speak(text, {voice})` devolve um
`<audio>` dela, para tocar no ritmo do que a página mostra.
