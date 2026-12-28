# Integrations / Pear Desktop / Player (subações)

## Reproduzir

- Classe: subação
- Código: 99911
- Tipo: PearPlay
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Começa a reprodução. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.

## Pausar

- Classe: subação
- Código: 99912
- Tipo: PearPause
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Pausa a reprodução. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.

## Alternar reprodução

- Classe: subação
- Código: 99913
- Tipo: PearTogglePlayback
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Toca quando pausado, pausa quando tocando. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.

## Próxima faixa

- Classe: subação
- Código: 99914
- Tipo: PearNextTrack
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Vai para a próxima música da fila. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.

## Faixa anterior

- Classe: subação
- Código: 99915
- Tipo: PearPreviousTrack
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Volta para a música anterior. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.

## Ir para posição

- Classe: subação
- Código: 99916
- Tipo: PearSeek
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Move a posição dentro da música que está tocando. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Segundos | `value` | `+10` avança 10 segundos, `-10` volta 10, e um número simples vai para aquele segundo. As variáveis são expandidas. |

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.

## Definir volume

- Classe: subação
- Código: 99917
- Tipo: PearSetVolume
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Define o volume. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Volume | `value` | 0 a 100 (o sinal `%` é permitido). As variáveis são expandidas. |

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.
- `pearVolume`: o volume definido.

## Alterar volume

- Classe: subação
- Código: 99918
- Tipo: PearChangeVolume
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Aumenta ou diminui o volume a partir de onde está. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Alterar | `value` | Quanto somar, como `10` ou `-10`. O resultado fica entre 0 e 100. |

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.
- `pearVolume`: o volume definido.

## Alternar mudo

- Classe: subação
- Código: 99919
- Tipo: PearToggleMute
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Silencia ou reativa o Pear Desktop. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.

## Adicionar à fila

- Classe: subação
- Código: 99920
- Tipo: PearAddtoQueue
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Encontra uma música e a adiciona à fila do Pear Desktop, depois confere se ela entrou onde foi colocada. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Música | `value` | Um link do YouTube Music ou do YouTube, um ID de vídeo ou palavras para buscar. Playlists, canais e álbuns são recusados. |
| Inserir | `extra` | `end` para o fim da fila; vazio coloca depois dos pedidos de música em espera. |

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.
- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: a música adicionada.
- `pearPosition`: onde ela está na fila.

## Remover da fila

- Classe: subação
- Código: 99921
- Tipo: PearRemovefromQueue
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Remove uma música da fila. Um pedido de música que ela remove também é esquecido. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Música | `value` | A posição na fila (1 é a próxima), ou o ID do vídeo ou o link. |

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.
- `pearTitle`, `pearArtist` e os outros valores de música da música removida.

## Limpar fila

- Classe: subação
- Código: 99922
- Tipo: PearClearQueue
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Esvazia a fila do Pear Desktop e esquece os pedidos de música. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.

## Obter faixa atual

- Classe: subação
- Código: 99923
- Tipo: PearGetCurrentTrack
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Lê a música que está tocando. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.
- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: a música.
- `pearPlaying`: `true` ou `false`, como texto.
- `pearPositionMs`: em que ponto dela está.
- `pearResult` é nulo quando nada toca.

## Obter fila

- Classe: subação
- Código: 99924
- Tipo: PearGetQueue
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Lê o que vem depois da música que está tocando. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.
- `pearList`: "#1 Artist - Title | #2 ...".
- `pearCount`: quantas músicas esperam.

## Pesquisar

- Classe: subação
- Código: 99925
- Tipo: PearSearch
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Busca no YouTube Music. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Palavras | `value` | O que procurar. As variáveis são expandidas. |

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.
- `pearTitle`, `pearArtist` e os outros valores de música da melhor correspondência.
- `pearCount`: quantos resultados.
- `pearResult`: todos os resultados.

## Curtir música

- Classe: subação
- Código: 99926
- Tipo: PearLikeSong
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Curte a música que está tocando. Uma música já curtida continua curtida. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.

## Não curtir música

- Classe: subação
- Código: 99927
- Tipo: PearDislikeSong
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Marca "não gostei" na música que está tocando. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.

## Alternar ordem aleatória

- Classe: subação
- Código: 99928
- Tipo: PearToggleShuffle
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Liga ou desliga a ordem aleatória. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.

## Alternar repetição

- Classe: subação
- Código: 99929
- Tipo: PearSwitchRepeat
- Categoria: Integrations/Pear Desktop/Player
- Requisitos: Pear Desktop conectado

Avança a repetição: desligada, todas, uma. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Horas | `value` | Quantos passos, de 1 a 3 (vazio é 1). |

### Argumentos

- `pearOk`: `true` ou `false`, como texto.
- `pearError`: vazio em caso de sucesso, ou o motivo da falha.
- `pearResult`: o que o Pear Desktop respondeu (`true` para um comando simples), ou nulo quando falhou.
