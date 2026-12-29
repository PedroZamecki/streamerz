# Integrations / Spotify / Player controls (subações)

## Play song or playlist

- Classe: subação
- Código: 99840
- Tipo: SpotifyPlayFrom
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Toca uma música, um álbum, uma playlist ou um artista. O valor é um link do Spotify, um URI ou palavras para buscar uma música. Liga o último dispositivo usado quando nenhum está ativo. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Música ou playlist | `value` | Link ou URI completo de música, álbum, artista ou playlist do Spotify. Palavras buscam uma música. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Cole o link completo de uma playlist para começar essa playlist.

## Toggle playback

- Classe: subação
- Código: 99841
- Tipo: SpotifyTogglePlayback
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Pausa quando está tocando e toca quando está pausado. O resultado é true quando passa a tocar. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: `true` ou `false` como texto, indicando se a reprodução está rodando agora.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Restart track

- Classe: subação
- Código: 99842
- Tipo: SpotifyRestartTrack
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Volta ao começo da música que está tocando. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Change volume

- Classe: subação
- Código: 99843
- Tipo: SpotifyChangeVolume
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Aumenta ou diminui o volume por uma quantia, por exemplo `10` ou `-10`, entre 0 e 100. O resultado é o novo volume. Dispara Volume changed quando mudou. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Mudança de volume | `value` | Número inteiro com sinal. `10` aumenta o volume em 10 pontos percentuais; `-10` o diminui. O resultado fica entre 0 e 100. |

### Argumentos

- `spotifyResult`: o volume resultante, de 0 a 100.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Digite `-10` para reduzir o volume em 10 pontos percentuais.

## Skip forward or back

- Classe: subação
- Código: 99844
- Tipo: SpotifySeekRelative
- Categoria: Integrations/Spotify/Player
- Requisitos: Login na API do Spotify

Move a posição dentro da música em alguns milissegundos, negativo para voltar. O resultado é a nova posição. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Mudança de posição | `value` | Número inteiro de milissegundos com sinal. `10000` avança 10 segundos; `-10000` volta. O resultado não pode ficar abaixo de zero. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: a posição resultante em milissegundos.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Digite `-10000` para voltar 10 segundos.

## Fade volume

- Classe: subação
- Código: 99845
- Tipo: SpotifyFadeVolume
- Categoria: Integrations/Spotify/Player
- Requisitos: um login no Spotify

Leva o volume do Spotify a um nível aos poucos, ao longo de um tempo. A ação espera o fade terminar. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Até o volume (0 a 100) | `value` | O volume em que terminar. |
| Em | `duration` | Quanto tempo o fade leva. Vazio: na hora. |

### Argumentos

- `spotifyVolume`: o volume em que terminou, como texto.

### Observações

- O Spotify aceita uma chamada por passo, então os passos vêm no máximo a cada quarto de segundo.

