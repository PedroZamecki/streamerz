# OBS Studio / Extras (subações)

O que o OBS faz além das subações do Streamer.bot: mover fontes, baixar o volume aos poucos, Modo Estúdio, atalhos e mais.

## Move or Size Source

- Classe: subação
- Código: 99750
- Tipo: ObsMoveSource
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Move, redimensiona, gira ou corta uma fonte em uma cena. Só o que está preenchido muda. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| sceneName | `sceneName` | A cena. |
| sourceName | `sourceName` | A fonte dentro dela. |
| Posição X | `x` | Onde fica o lado esquerdo, em pixels. |
| Posição Y | `y` | Onde fica o topo, em pixels. |
| Tamanho em % | `scale` | O tamanho como porcentagem do original (100 é o normal), nas duas direções. |
| Rotação em graus | `rotation` | Graus. |
| Corte à esquerda | `cropLeft` | Pixels cortados à esquerda. |
| Corte à direita | `cropRight` | Pixels cortados à direita. |
| Corte superior | `cropTop` | Pixels cortados no topo. |
| Corte inferior | `cropBottom` | Pixels cortados embaixo. |

### Argumentos

Nenhum valor definido.

### Observações

- As variáveis são preenchidas primeiro, então uma posição pode vir da ação.

## Set Volume

- Classe: subação
- Código: 99751
- Tipo: ObsSetVolume
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Define o volume de uma entrada, na hora ou aos poucos. Bom para baixar a música enquanto alguém fala. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| inputName | `inputName` | A fonte de áudio. |
| Nível | `level` | O volume a atingir. |
| Em | `unit` | Porcentagem (100 é o normal) ou decibéis (0 é o normal). |
| Fade em | `fade` | Quanto tempo a mudança leva. 0: na hora. Vai em passos de um décimo de segundo, até cem. |

### Argumentos

Nenhum valor definido.

### Observações

- A ação espera enquanto o fade acontece.

## Set Audio Monitor

- Classe: subação
- Código: 99752
- Tipo: ObsSetMonitor
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Escolhe se o OBS toca uma entrada nos seus fones e se também a envia para a saída. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| inputName | `inputName` | A fonte de áudio. |
| monitor | `monitor` | Desligado, só monitoramento ou monitoramento e saída. |

### Argumentos

Nenhum valor definido.

## Studio Mode

- Classe: subação
- Código: 99753
- Tipo: ObsStudioMode
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Liga, desliga ou alterna o Modo Estúdio. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| Giro | `state` | Ligado, Desligado ou Alternar. |

### Argumentos

- `obsStudioMode`: verdadeiro quando está ligado agora.

## Set Preview Scene

- Classe: subação
- Código: 99754
- Tipo: ObsSetPreviewScene
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Escolhe a cena da prévia do Modo Estúdio. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| sceneName | `sceneName` | A cena. |

### Argumentos

Nenhum valor definido.

## Trigger Studio Transition

- Classe: subação
- Código: 99755
- Tipo: ObsTriggerStudioTransition
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Envia a prévia para o programa, como o botão Transição do Modo Estúdio. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |

### Argumentos

Nenhum valor definido.

## Set Transition

- Classe: subação
- Código: 99756
- Tipo: ObsSetTransition
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Escolhe a transição de cena e quanto ela dura. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| Transição | `transitionName` | A transição, pelo nome. Vazio: mantém a atual. |
| Duração | `duration` | Em milissegundos. Vazio: mantém a atual. |

### Argumentos

Nenhum valor definido.

## Virtual Camera

- Classe: subação
- Código: 99757
- Tipo: ObsVirtualCamera
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Inicia, para ou alterna a câmera virtual do OBS. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| Giro | `state` | Iniciar, Parar ou Alternar. |

### Argumentos

- `obsVirtualCamera`: verdadeiro quando está ligada agora.

## Split Recording

- Classe: subação
- Código: 99758
- Tipo: ObsSplitRecording
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Fecha o arquivo de gravação e começa um novo sem parar a gravação. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |

### Argumentos

Nenhum valor definido.

### Observações

- O OBS precisa gravar com a divisão de arquivo disponível (OBS 30.2 ou mais novo).

## Trigger Hotkey

- Classe: subação
- Código: 99759
- Tipo: ObsTriggerHotkey
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Pressiona um dos atalhos do OBS pelo nome. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| Nome do atalho | `hotkeyName` | O nome do atalho dentro do OBS, como `OBSBasic.StartStreaming`. |

### Argumentos

Nenhum valor definido.

## Switch Profile

- Classe: subação
- Código: 99760
- Tipo: ObsSwitchProfile
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Troca o perfil do OBS. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| Perfil | `profileName` | O perfil. |

### Argumentos

Nenhum valor definido.

## Switch Scene Collection

- Classe: subação
- Código: 99761
- Tipo: ObsSwitchSceneCollection
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Troca a coleção de cenas do OBS. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| Coleção de cenas | `collectionName` | A coleção de cenas. |

### Argumentos

Nenhum valor definido.

## Get Last Replay File

- Classe: subação
- Código: 99762
- Tipo: ObsGetLastReplay
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Diz onde está o último replay salvo pelo replay buffer, para enviá-lo a algum lugar (ao Discord com Upload File). Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |

### Argumentos

- `obsReplayPath`: o caminho do arquivo.

## Set Filter Settings

- Classe: subação
- Código: 99763
- Tipo: ObsSetFilterSettings
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Muda algumas configurações de um filtro, como o tamanho de um desfoque ou o matiz de uma correção de cor. As outras ficam. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| sourceName | `sourceName` | A fonte em que o filtro está. |
| filterName | `filterName` | O filtro. |
| Configurações (Nome=valor) | `settings` | Linhas Nome=valor. Um valor `true`, `false` ou número é enviado assim; o resto, como texto. |

### Argumentos

Nenhum valor definido.

## Set Input Settings

- Classe: subação
- Código: 99764
- Tipo: ObsSetInputSettings
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Muda algumas configurações de uma entrada, como o texto de uma fonte de texto ou o endereço de uma fonte de navegador. As outras ficam. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| inputName | `inputName` | A entrada. |
| Configurações (Nome=valor) | `settings` | Linhas Nome=valor, digitadas como em Set Filter Settings. |

### Argumentos

Nenhum valor definido.

## Show Source For a While

- Classe: subação
- Código: 99765
- Tipo: ObsShowSourceFor
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Mostra uma fonte por um tempo e a esconde de novo: uma etapa no lugar de mostrar, esperar e esconder. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| sceneName | `sceneName` | A cena. |
| sourceName | `sourceName` | A fonte dentro dela. |
| Duração | `duration` | Por quanto tempo ela fica à mostra. |
| Esperar até esconder de novo | `wait` | Ligado: a ação espera até ela ser escondida. Desligado: a ação segue e a fonte se esconde sozinha. |

### Argumentos

Nenhum valor definido.

## Output

- Classe: subação
- Código: 99766
- Tipo: ObsOutput
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Inicia, para ou alterna uma das saídas do OBS pelo nome, como um destino de multistream ou uma tela vertical que um plugin adiciona. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| Saída | `outputName` | O nome da saída, como o OBS a lista. A lista oferece as que o OBS tem. |
| Estado | `state` | Iniciar, parar ou alternar. |

### Argumentos

- `obsOutputActive`: verdadeiro quando a saída está rodando depois da etapa.

## Lock Source

- Classe: subação
- Código: 99767
- Tipo: ObsLockSource
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Trava ou destrava uma fonte em uma cena, para ela não ser movida sem querer. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| sceneName | `sceneName` | A cena. |
| sourceName | `sourceName` | A fonte dentro dela. |
| Estado | `state` | Travar, destravar ou alternar. |

### Argumentos

- `obsSourceLocked`: verdadeiro quando a fonte está travada depois da etapa.

## Set Audio Sync Offset

- Classe: subação
- Código: 99768
- Tipo: ObsSetAudioSyncOffset
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Define quanto o áudio de uma fonte é deslocado no tempo, para casar com o vídeo. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| Fonte | `inputName` | A fonte de áudio. |
| Atraso (ms, -950 a 20000) | `offset` | Milissegundos. Fora da faixa do OBS, fica no limite mais próximo. |

### Argumentos

Nenhum valor definido.

## Set Audio Balance

- Classe: subação
- Código: 99769
- Tipo: ObsSetAudioBalance
- Categoria: OBS Studio/Extras
- Requisitos: uma conexão com o OBS (Apps de live)

Desloca o áudio de uma fonte para a esquerda ou a direita (pan). Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| connectionId | `connectionId` | A conexão com o OBS a usar. Vazio: qualquer uma que esteja conectada. |
| Fonte | `inputName` | A fonte de áudio. |
| Balanço (0 esquerda, 50 meio, 100 direita) | `balance` | Onde o som fica. Vazio: no meio. |

### Argumentos

Nenhum valor definido.

