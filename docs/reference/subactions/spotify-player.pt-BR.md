# Integrations / Spotify / Player (subações)

## Obter música atual

- Classe: subação
- Código: 99810
- Tipo: SpotifyGetCurrent
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Lê a música atual do Spotify. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: os detalhes da música como objeto, ou nulo quando nada toca.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Obter dispositivos

- Classe: subação
- Código: 99811
- Tipo: SpotifyGetDevices
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Lista os dispositivos disponíveis no Spotify. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: objeto com os dispositivos disponíveis, os IDs e o estado de atividade.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Obter fila

- Classe: subação
- Código: 99812
- Tipo: SpotifyGetQueue
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Lê a fila de reprodução do Spotify. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: a música atual e as da fila, como objeto.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Reproduzir

- Classe: subação
- Código: 99813
- Tipo: SpotifyPlay
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Retoma a reprodução do Spotify. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Pausar

- Classe: subação
- Código: 99814
- Tipo: SpotifyPause
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Pausa a reprodução do Spotify. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Próxima música

- Classe: subação
- Código: 99815
- Tipo: SpotifyNext
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Pula para a próxima música do Spotify. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Música anterior

- Classe: subação
- Código: 99816
- Tipo: SpotifyPrevious
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Volta para a música anterior do Spotify. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Ir para posição

- Classe: subação
- Código: 99817
- Tipo: SpotifySeek
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Vai para uma posição, em milissegundos, na música atual. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Posição | `value` | Posição a partir do começo, em milissegundos. Por exemplo, `30000` vai para os 30 segundos. Variáveis como `%group.position%` são expandidas. |

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Digite `30000` para pular para 0:30.

## Definir volume

- Classe: subação
- Código: 99818
- Tipo: SpotifySetVolume
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Define o volume do Spotify, de 0 a 100. Dispara Volume changed quando difere do último visto. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Volume | `value` | Número inteiro de 0 a 100. Por exemplo, `25` define 25 por cento. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Digite `25` para baixar o player para 25 por cento.

## Adicionar à fila

- Classe: subação
- Código: 99819
- Tipo: SpotifyAddToQueue
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Adiciona à fila do Spotify uma música encontrada por link ou palavras. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Música | `value` | Link completo ou URI de uma música do Spotify, ou palavras para buscar. Uma busca usa a melhor correspondência. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: URI da música adicionada à fila.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Use `%rawInput%` depois de um comando de chat para buscar a música do espectador.

## Transferir reprodução

- Classe: subação
- Código: 99820
- Tipo: SpotifyTransferPlayback
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Passa a reprodução para o dispositivo com o ID informado. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do dispositivo | `value` | ID de Get devices. Use o ID, não o nome visível do dispositivo. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Execute Get devices, veja `spotifyResult` e digite aqui o ID do dispositivo escolhido.

## Definir modo aleatório

- Classe: subação
- Código: 99821
- Tipo: SpotifySetShuffle
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Liga (`true`) ou desliga (`false`) a ordem aleatória. Dispara Shuffle changed quando muda. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Ordem aleatória | `value` | `true` para ligar a ordem aleatória ou `false` para desligar. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Digite `false` para desligar a ordem aleatória antes de tocar uma playlist.

## Definir repetição

- Classe: subação
- Código: 99822
- Tipo: SpotifySetRepeat
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Define a repetição como `off`, `track` ou `context`. Dispara Repeat changed quando muda. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Repetir | `value` | `off` desliga a repetição, `track` repete a música, `context` repete o álbum ou a playlist. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Digite `track` para repetir a música atual.

## Obter estado da reprodução

- Classe: subação
- Código: 99823
- Tipo: SpotifyGetPlayback
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Lê o que o player está fazendo. Também define `spotifyPlaying`, `spotifyVolume`, `spotifyShuffle`, `spotifyRepeat` e `spotifyDevice` e dispara os gatilhos de mudança deles. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: estado da reprodução, com o dispositivo e o item atual, quando o Spotify o fornece.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.
- `spotifyPlaying`, `spotifyVolume`, `spotifyShuffle`, `spotifyRepeat`, `spotifyDevice`: o estado informado pelo Spotify, como texto.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Obter reproduções recentes

- Classe: subação
- Código: 99824
- Tipo: SpotifyGetRecentlyPlayed
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Lê as últimas músicas tocadas. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: objeto com até 50 itens tocados recentemente.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.
