# Sons

O Streamerz toca os sons ele mesmo: um som de alerta, uma mesa de som, música entre cenas. Não é preciso nenhuma
fonte de navegador no OBS. Capture a saída no OBS (áudio da área de trabalho, ou a saída que você escolher) para
colocar os sons na live.

Nada é aberto até um som tocar. O primeiro som abre a saída, e ela é fechada de novo depois que o último
termina, então um Streamerz que não toca nada não gasta nada com isso. No Linux a saída é um pequeno processo
de áudio (`Streamerz --sound-output`) que começa com o primeiro som e termina depois do último, então a
biblioteca de áudio do sistema nunca é carregada no próprio Streamerz. O primeiro som depois de um silêncio
espera por ele (algumas dezenas de milissegundos); os seguintes não.

## Tocar um som a partir de uma ação

1. Em **Ações**, adicione a subação **Play Sound** (Core > Sounds).
2. Escolha o arquivo: MP3, WAV, OGG, M4A ou FLAC.
3. Defina o volume (0 a 100) e, se quiser pará-lo depois, dê um **Nome do som**.

**Terminar de tocar antes de seguir** vem ligado: a próxima subação da ação espera o som acabar. Desligue
para mostrar algo enquanto o som toca.

**Juntos ou um depois do outro.** Vários sons tocam juntos (até 16, somando todas as saídas):
desligue **Terminar de tocar antes de seguir** em cada Play Sound e todos começam ao mesmo tempo. Deixe ligado
e cada um começa quando o anterior termina. Qualquer mistura dos dois funciona em uma mesma ação.

**Play Sound From Folder** escolhe um som ao acaso em uma pasta (e nas pastas dela, com **Incluir as
subpastas**). Não escolhe o mesmo som duas vezes seguidas enquanto a pasta tiver outro.

## Sons que vêm com o Streamerz

Dezessete sons curtos vêm prontos, gerados pelo próprio Streamerz (sem licença para se preocupar, nada para baixar):
`follow`, `subscription`, `gifted`, `tip`, `cheer`, `raid`, `goal`, `gift`, `win`, `message`, `command`,
`countdown`, `oops`, `whoosh` (para transições) e os do assistente, `ai-done`, `ai-asks` e `ai-stopped`.

- Na **Biblioteca** eles aparecem em Streamerz: toque-os, coloque um no Painel ou crie uma ação.
- Em um overlay, use `sounds/follow.wav` (ou outro nome). Um arquivo do overlay com esse nome tem prioridade.
- Os arquivos são gravados em `sounds/streamerz` quando um deles é usado pela primeira vez.

## Controlar o que toca

| Subação | O que faz |
| --- | --- |
| Stop Sound Playback | Para os sons de um nome |
| Stop All Sound Playback | Para todos os sons |
| Set Sound Volume | Muda o volume dos sons de um nome (ou de todos), com transição |
| Pause Sound, Resume Sound | Pausa os sons de um nome (ou todos) onde estão, e os retoma |
| Set Master Volume | Muda o volume de todos os sons, agora e depois |
| Get Sound Info | Lê a duração e o formato de um arquivo em argumentos, sem tocar |
| Play Sound In Overlay | Toca um arquivo nas páginas abertas de um overlay: a fonte de navegador o toca, então o OBS o mistura com essa fonte |
| Set Sound Device | Escolhe a saída que Padrão significa para o Streamerz (guardada em Saída) |

Os gatilhos **Sound Started** e **Sound Ended** (Core > Sounds) rodam uma ação quando um som começa e
quando termina, com o nome, o arquivo e por que terminou (`finished`, `stopped` ou `failed`). Um som tocado por
uma ação que esses gatilhos iniciaram não dispara nenhum deles de novo. **Sound Device Changed** roda uma quando uma saída
aparece ou some (fones conectados), com `device`, `deviceName` e `available`; o Streamerz só escuta
isso enquanto uma ação tem o gatilho.

## A página Sons

**Sons** (Automação) mostra uma parte de cada vez, escolhida em **Mostrar**:

- **Tocando**: o que toca agora, a saída, o ponto em que está e o volume. Parar, Pausar ou Retomar, Volume e
  Parar todos; o menu do botão direito tem o mesmo.
- **Biblioteca**: todos os sons que o Streamerz conhece: os que as ações tocam, os dos overlays e os da pasta
  `sounds` ao lado do `streamerz.json` (Adicionar um som copia um para lá, Abrir pasta a mostra). Tocar (no
  monitor), Copiar caminho, Usado por, Nova ação com este som (uma ação com Play Sound pronta, para um atalho,
  uma tecla do Stream Deck ou um comando) e Adicionar ao Painel. Um arquivo que uma ação cita e não está lá diz isso.
- **Painel**: botões a um toque, cada um com o som, o volume e a saída. Tocar, Editar, Mover para cima, Excluir e
  Nova ação com este som. **Copiar o endereço da doca** dá o Painel como uma doca do OBS (Docks, Custom
  Browser Docks): um botão para cada som, assinado com uma chave deste computador, então só ele os toca.
- **Vozes**: as vozes que falam (texto para fala).
- **Saída**: o dispositivo padrão, o dispositivo de **monitor** (onde as prévias tocam: quem transmite ouve,
  o OBS não as captura quando é outro dispositivo), o volume geral e quantos sons tocam ao
  mesmo tempo, com um som de teste para cada dispositivo.

## Saídas

**Dispositivo de áudio** em Play Sound escolhe a saída, na lista das saídas deste computador ou digitada. Deixe
vazio (Padrão) para a que as configurações de Saída escolheram, senão a padrão do sistema. No Windows é o
nome que o Windows mostra para a saída (`Speakers (Realtek(R) Audio)`); no Linux é o nome do sink do PulseAudio ou
PipeWire, listado pela descrição. Uma saída que não está conectada toca na padrão no lugar.
`Monitor` como dispositivo toca no dispositivo de monitor.

No Linux, os sons precisam do PulseAudio ou do PipeWire (com o serviço PulseAudio dele, como todo ambiente tem).

## Ações do Streamer.bot

Play Sound, Play Sound From Folder, Stop Sound Playback e Stop All Sound Playback funcionam como no Streamer.bot,
com os mesmos campos, então ações importadas tocam os sons delas. Um caminho do Windows (`C:\Sounds\boom.mp3`) em uma
ação importada no Linux precisa que o arquivo seja escolhido de novo.

## Conferir aqui

`node dev/test-sounds.mjs <a sound file>` comanda uma instância de desenvolvimento (WebSocket 8095) na saída real
deste computador: três cópias do arquivo de uma vez, uma parada pelo nome, as outras com o volume baixando; duas seguidas por
uma ação, a segunda começando quando a primeira termina; quatro de uma vez pelo pedido, cada resposta com
o próprio som; e a saída fechada depois de cada caso. Com `STREAMERZ_PID` definido, ele mostra a memória, as threads
e a CPU enquanto tocam e depois, e confere que o processo de áudio termina com o último som e que o
PulseAudio nunca é carregado no Streamerz. Feito com um MP3 de 18 s no PipeWire, em uma compilação de desenvolvimento: quatro de uma vez
usaram 2,5% de um núcleo, e a memória depois dos sons fica 0,8 MB acima do início (o código dos decodificadores, lido
uma vez), igual depois de cada rodada; com o PulseAudio carregado no Streamerz eram 3,3 MB.
