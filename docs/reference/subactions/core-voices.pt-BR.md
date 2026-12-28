# Core / Voices (subações)

Subações que falam um texto em voz alta com as vozes deste computador (veja [Vozes](../../VOICES.pt-BR.md)). Só no Streamerz: o Streamer.bot não tem vozes próprias.

As falas esperam umas pelas outras: há uma fila para cada saída (e uma para cada overlay), então duas falas nunca se sobrepõem ali.

## Speak

- Classe: subação
- Código: 99320
- Tipo: Speak
- Categoria: Core/Voices
- Requisitos: uma voz (espeak-ng no Linux, uma voz de fala no Windows)

Fala um texto em voz alta. Os filtros deixam uma mensagem de chat própria para ler: tiram links, nomes de emotes, comandos e as palavras que você não quer que sejam lidas, limitam letras repetidas e cortam mensagens longas.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Texto | `text` | O que falar. As variáveis são preenchidas (`%rawInput%`, `%message%`). |
| Voz | `voice` | Uma voz deste computador. Vazio: a do próprio espectador (Set User Voice), senão a padrão da página Vozes. |
| Volume | `volume` | 0 a 100. Vazio: o padrão. |
| Velocidade | `speed` | 0,5 a 3; 1 é a velocidade normal da voz. Vazio: o padrão. |
| Tom | `pitch` | 0,5 a 1,5; 1 é o tom normal da voz. Vazio: o padrão. |
| Dispositivo de áudio | `device` | A saída. Vazio: Default. `Monitor`: o dispositivo de monitoramento. |
| Tocar em um overlay | `overlay` | Um overlay cujas páginas abertas tocam a fala no lugar (o som da fonte de navegador, então o OBS a mistura ali). |
| Terminar de tocar antes de seguir | `finishBeforeContinuing` | Ligado (o padrão): a ação espera até a fala terminar. |
| Dito antes | `prefix` | Falado antes do texto, como `%user% says`. |
| Pular links | `skipLinks` | Tira endereços web. |
| Pular nomes de emotes | `skipEmotes` | Tira os emotes da mensagem que iniciou a ação. |
| Pular comandos | `skipCommands` | Não fala nada quando o texto começa com `!`. |
| Máximo de uma letra seguida | `maxRepeat` | `nooooooo` vira `nooo` com 3. 0: como foi escrito. |
| No máximo tantos caracteres | `maxLength` | Corta em uma palavra. 0: tudo. |
| Palavras nunca lidas | `blockedWords` | Uma palavra ou frase por linha, sem diferenciar maiúsculas. |
| Usuários nunca lidos | `skipUsers` | Um por linha (bots): as mensagens deles não são faladas. |

### Argumentos

- `speechDurationMs`: quanto tempo falou, quando a ação esperou.
- `speechReason`: como terminou: `finished`, `stopped`, `skipped` (limpa, ou a fala está desligada) ou `failed`.
- `speechSkipped`: `True` quando os filtros não deixaram nada para falar.

## Speak To File

- Classe: subação
- Código: 99321
- Tipo: SpeakToFile
- Categoria: Core/Voices
- Requisitos: uma voz

Grava a fala em um arquivo WAV em vez de tocá-la.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Texto | `text` | O que falar. As variáveis são preenchidas. |
| Voz | `voice` | Como em Speak. |
| Velocidade | `speed`, `pitch` | Como em Speak. |
| Arquivo | `file` | Onde gravar. Vazio: um arquivo novo na pasta `sounds` ao lado de `streamerz.json`. |

### Argumentos

- `speechFile`: o arquivo gravado.
- `speechDurationMs`: a duração dele.

## Stop Speaking

- Classe: subação
- Código: 99322
- Tipo: StopSpeaking
- Categoria: Core/Voices
- Requisitos: nada

Para o que está sendo falado agora. Cada fila segue com a próxima fala.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

## Clear Speech Queue

- Classe: subação
- Código: 99323
- Tipo: ClearSpeechQueue
- Categoria: Core/Voices
- Requisitos: nada

Descarta as falas que esperam a vez (cada uma termina como `skipped`). O que está sendo falado continua.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

## Set Speech Paused

- Classe: subação
- Código: 99324
- Tipo: SetSpeechPaused
- Categoria: Core/Voices
- Requisitos: nada

Pausa a fala onde está ou a retoma.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Estado | `state` | 0 Retomar, 1 Pausar, 2 Alternar. |

### Argumentos

Nenhum valor definido.

## Set Speech Enabled

- Classe: subação
- Código: 99325
- Tipo: SetSpeechEnabled
- Categoria: Core/Voices
- Requisitos: nada

Desliga a fala (nada é dito, o que espera é descartado) ou a liga de novo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Estado | `state` | 0 Desativar, 1 Ativar, 2 Alternar. |

### Argumentos

Nenhum valor definido.

## Set User Voice

- Classe: subação
- Código: 99326
- Tipo: SetUserVoice
- Categoria: Core/Voices
- Requisitos: nada

Dá a um espectador uma voz própria: o Speak a usa quando não indica uma voz. Ela fica na variável de usuário `ttsVoice`.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| De quem é a voz | `source` | 0 o usuário que executou a ação, 1 o usuário alvo. |
| Voz | `voice` | Uma voz deste computador. Vazio: volta à padrão. |

### Argumentos

Nenhum valor definido.

## Get Voices

- Classe: subação
- Código: 99327
- Tipo: GetVoices
- Categoria: Core/Voices
- Requisitos: nada

Lê as vozes deste computador.

### Argumentos

- `voices`: uma lista JSON de `{id, name, language, gender}`.
- `voiceCount`: quantas.

### Campos

Nenhum.
