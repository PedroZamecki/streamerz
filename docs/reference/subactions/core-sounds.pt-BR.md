# Core / Sounds (subações)

Subações que tocam sons pelo próprio Streamerz, nos alto-falantes deste computador ou em outra saída, sem fonte de navegador no OBS. Nada é aberto até um som tocar, e a saída é fechada depois do último. Veja [Sons](../../SOUNDS.pt-BR.md).

## Play Sound

- Classe: subação
- Código: 1
- Tipo: PlaySound
- Categoria: Core/Sounds
- Requisitos: PulseAudio ou PipeWire no Linux (nada no Windows)

Toca um arquivo de som: MP3, WAV, OGG, M4A ou FLAC.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Arquivo de som | `soundFile` | O arquivo a tocar. As variáveis são preenchidas. Um caminho que não é absoluto é lido ao lado de `streamerz.json`. |
| Dispositivo de áudio | `device` | A saída onde tocar. Vazio, `Default` ou `Application Default` é a saída padrão do sistema. Uma saída que não está conectada cai para a padrão. |
| Volume | `volume` | 0 a 100 (o controle do Streamer.bot). Um número de 0 a 1 é lido como fração. |
| Terminar de tocar antes de seguir | `finishBeforeContinuing` | Ligado: a próxima subação espera o som terminar. Desligado: o som continua tocando enquanto a ação segue. |
| Nome do som | `soundName` | Um nome para Stop Sound Playback, Set Sound Volume, Pause Sound e Resume Sound. |
| Usar o nome do arquivo como nome | `useFileNameAsName` | O nome do arquivo, sem a extensão, é o nome do som. |

### Argumentos

- `soundLength`: a duração do som em segundos.
- `soundLengthMs`: a duração do som em milissegundos.

### Observações

- No máximo 16 sons tocam ao mesmo tempo; outro é recusado, com uma linha no registro.
- Um arquivo que não pode ser tocado informa o motivo no registro, e a ação continua.
- Ela dispara **Sound Started** quando começa e **Sound Ended** quando termina.

## Play Sound From Folder

- Classe: subação
- Código: 7
- Tipo: PlaySoundFromFolder
- Categoria: Core/Sounds
- Requisitos: PulseAudio ou PipeWire no Linux (nada no Windows)

Toca um som sorteado de uma pasta.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Pasta | `folder` | A pasta de arquivos de som (MP3, WAV, OGG, M4A, FLAC). Os outros arquivos ficam de fora. |
| Incluir as subpastas | `recursive` | Sorteia também nas pastas dentro dela. |
| Não repetir o mesmo som seguido | `avoidRepeats` | Só no Streamerz, ligado por padrão: o último som desta pasta não é sorteado de novo enquanto houver outro. |
| Dispositivo de áudio | `device` | Como em Play Sound. |
| Volume | `volume` | Como em Play Sound. |
| Terminar de tocar antes de seguir | `finishBeforeContinuing` | Como em Play Sound. |
| Nome do som | `soundName` | Como em Play Sound. |
| Usar o nome do arquivo como nome | `useFileNameAsName` | Como em Play Sound. |

### Argumentos

- `randomSoundFile`: o caminho completo do som sorteado.
- `randomSoundFileName`: o nome do arquivo.
- `soundLength`: a duração em segundos.
- `soundLengthMs`: a duração em milissegundos.

### Observações

- Uma pasta vazia ou ausente informa o motivo no registro, e a ação continua.

## Stop All Sound Playback

- Classe: subação
- Código: 30001
- Tipo: StopAllSoundPlayback
- Categoria: Core/Sounds
- Requisitos: nada

Para todos os sons que o Streamerz está tocando.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Um Play Sound que espera o fim do som segue na hora.

## Stop Sound Playback

- Classe: subação
- Código: 30002
- Tipo: StopSoundPlayback
- Categoria: Core/Sounds
- Requisitos: nada

Para os sons com um nome.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do som | `soundName` | O nome dado em Play Sound. Maiúsculas e minúsculas não importam. Vazio não para nada. |

### Argumentos

Nenhum valor definido.

### Observações

- Todos os sons com esse nome param, em todas as saídas.

## Set Sound Volume

- Classe: subação
- Código: 99300
- Tipo: SetSoundVolume
- Categoria: Core/Sounds
- Requisitos: nada

Muda o volume de sons que estão tocando, na hora ou em um fade. Só no Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do som | `soundName` | Os sons a mudar. Vazio muda todos os que estão tocando. |
| Volume | `volume` | 0 a 100. |
| Transição | `fadeMs` | Quanto tempo a mudança leva, em milissegundos (0: na hora). Um fade até 0 deixa o som tocando em silêncio. |

### Argumentos

Nenhum valor definido.

### Observações

- Para sumir com um som aos poucos e pará-lo, faça um fade até 0 e depois use Stop Sound Playback após um Delay do mesmo tamanho.

## Pause Sound

- Classe: subação
- Código: 99301
- Tipo: PauseSound
- Categoria: Core/Sounds
- Requisitos: nada

Pausa sons que estão tocando, onde estiverem. Só no Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do som | `soundName` | Os sons a pausar. Vazio pausa todos. |

### Argumentos

Nenhum valor definido.

### Observações

- Um som pausado mantém a saída aberta até ser retomado ou parado.

## Resume Sound

- Classe: subação
- Código: 99302
- Tipo: ResumeSound
- Categoria: Core/Sounds
- Requisitos: nada

Continua sons pausados de onde estavam. Só no Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do som | `soundName` | Os sons a retomar. Vazio retoma todos. |

### Argumentos

Nenhum valor definido.

### Observações

- Um som que não está pausado fica como está.

## Set Master Volume

- Classe: subação
- Código: 99303
- Tipo: SetMasterVolume
- Categoria: Core/Sounds
- Requisitos: nada

Muda o volume de todos os sons que o Streamerz toca, agora e depois. Só no Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Volume | `volume` | 0 a 100. |
| Transição | `fadeMs` | Quanto tempo a mudança leva para os sons que estão tocando, em milissegundos. |

### Argumentos

Nenhum valor definido.

### Observações

- O volume geral é mantido até o Streamerz fechar.

## Get Sound Info

- Classe: subação
- Código: 99304
- Tipo: GetSoundInfo
- Categoria: Core/Sounds
- Requisitos: nada

Lê a duração e o formato de um arquivo de som sem tocá-lo. Só no Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Arquivo de som | `soundFile` | O arquivo a ler. As variáveis são preenchidas. |

### Argumentos

- `soundLength`: a duração em segundos.
- `soundLengthMs`: a duração em milissegundos.
- `soundFormat`: a extensão do arquivo, como `mp3`.
- `soundChannels`: 1 para mono, 2 para estéreo.
- `soundRate`: amostras por segundo, como `44100`.

### Observações

- Um arquivo que não pode ser lido informa o motivo no registro e não define nada.

## Play Sound In Overlay

- Classe: subação
- Código: 99305
- Tipo: PlaySoundInOverlay
- Categoria: Core/Sounds
- Requisitos: o servidor HTTP ligado e uma página do overlay aberta (no OBS, para o OBS ouvir)

Toca um som nas páginas abertas de um overlay em vez da saída deste computador: a fonte de navegador o toca, então o OBS o mistura com essa fonte, com volume e filtros próprios. A página não precisa de código para isso. Só no Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Overlay | `overlay` | O nome do overlay. As variáveis são preenchidas. |
| Som | `soundFile` | Um dos arquivos do overlay (`sounds/ding.mp3`) ou um endereço web. As variáveis são preenchidas. |
| Volume | `volume` | 0 a 100. |
| Nome do som | `soundName` | Um nome, para Stop Sound Playback poder pará-lo. |

### Argumentos

- `overlayPages`: quantas páginas do overlay estavam abertas para tocá-lo.

### Observações

- Stop All Sound Playback e Stop Sound Playback também param os sons que os overlays tocam.
- Um arquivo que não é do overlay informa o motivo no registro.

## Set Sound Device

- Classe: subação
- Código: 99306
- Tipo: SetSoundDevice
- Categoria: Core/Sounds
- Requisitos: nada

Escolhe a saída que Default significa para o Streamerz: todo Play Sound deixado em Default passa a tocar nela. Fica nas configurações de Saída da página Sons. Só no Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Dispositivo | `device` | O nome da saída, escolhido na lista ou digitado. `Default` ou vazio: volta à padrão do sistema. As variáveis são preenchidas. |

### Argumentos

Nenhum valor definido.

### Observações

- Um som que já está tocando fica onde está; o próximo vai para o novo dispositivo.
- Uma saída que não existe quando um som toca: o som sai na padrão do sistema, e o registro avisa.
