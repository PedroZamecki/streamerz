# Integrations / Spotify / Library (subações)

## Unlike song

- Classe: subação
- Código: 99850
- Tipo: SpotifyUnlikeSong
- Categoria: Integrations/Spotify/Library
- Requisitos: Login na API do Spotify

Tira a música que está tocando das músicas curtidas. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a música atual na conta do Spotify.

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Is song liked

- Classe: subação
- Código: 99851
- Tipo: SpotifyIsSongLiked
- Categoria: Integrations/Spotify/Library
- Requisitos: Login na API do Spotify

Diz se a música que está tocando está nas curtidas. O resultado é true ou false. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a música atual na conta do Spotify.

### Argumentos

- `spotifyResult`: `true` ou `false` como texto, indicando se a música atual está curtida.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Get liked songs

- Classe: subação
- Código: 99852
- Tipo: SpotifyGetLikedSongs
- Categoria: Integrations/Spotify/Library
- Requisitos: Login na API do Spotify

Lê as últimas 50 músicas curtidas. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: objeto com até 50 músicas curtidas.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Follow artist

- Classe: subação
- Código: 99853
- Tipo: SpotifyFollowArtist
- Categoria: Integrations/Spotify/Library
- Requisitos: Login na API do Spotify

Segue o artista da música que está tocando. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a música atual na conta do Spotify.

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Unfollow artist

- Classe: subação
- Código: 99854
- Tipo: SpotifyUnfollowArtist
- Categoria: Integrations/Spotify/Library
- Requisitos: Login na API do Spotify

Deixa de seguir o artista da música que está tocando. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a música atual na conta do Spotify.

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Get followed artists

- Classe: subação
- Código: 99855
- Tipo: SpotifyGetFollowedArtists
- Categoria: Integrations/Spotify/Library
- Requisitos: Login na API do Spotify

Lê os primeiros 50 artistas que o streamer segue. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: objeto com até 50 artistas seguidos.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.
