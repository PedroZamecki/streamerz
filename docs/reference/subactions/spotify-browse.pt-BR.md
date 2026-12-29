# Integrations / Spotify / Browse (subações)

## Get profile

- Classe: subação
- Código: 99870
- Tipo: SpotifyGetProfile
- Categoria: Integrations/Spotify/Browse
- Requisitos: Login na API do Spotify

Lê o perfil do Spotify do streamer: nome, país, plano e seguidores. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: objeto do perfil, com os campos que o Spotify disponibiliza para a conta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Get top songs

- Classe: subação
- Código: 99871
- Tipo: SpotifyGetTopTracks
- Categoria: Integrations/Spotify/Browse
- Requisitos: Login na API do Spotify

Lê as 20 músicas que o streamer mais ouve. O período é `short` (4 semanas), `medium` (6 meses, o padrão) ou `long` (todo o tempo). Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Período | `value` | `short` para cerca de quatro semanas, `medium` para cerca de seis meses ou `long` para todo o tempo. Em branco usa `medium`. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: objeto com até 20 músicas mais ouvidas no período escolhido.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Digite `short` para as músicas mais ouvidas recentemente.

## Get top artists

- Classe: subação
- Código: 99872
- Tipo: SpotifyGetTopArtists
- Categoria: Integrations/Spotify/Browse
- Requisitos: Login na API do Spotify

Lê os 20 artistas que o streamer mais ouve. O período é `short`, `medium` ou `long`. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Período | `value` | `short`, `medium` ou `long`. Em branco usa `medium`. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: objeto com até 20 artistas mais ouvidos no período escolhido.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Digite `long` para os artistas mais ouvidos de todos os tempos.

## Search

- Classe: subação
- Código: 99873
- Tipo: SpotifySearch
- Categoria: Integrations/Spotify/Browse
- Requisitos: Login na API do Spotify

Busca no Spotify e lê os 10 primeiros resultados. O tipo é música (o padrão), artista, álbum ou playlist. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Buscar | `value` | Palavras para buscar, como um artista e o título da música. As variáveis são expandidas. |
| Tipo | `extra` | `track`, `artist`, `album` ou `playlist`. Em branco busca músicas. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: objeto com até 10 resultados do tipo escolhido.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Busque `jazz` com o Tipo `playlist`.

## Get current artist

- Classe: subação
- Código: 99874
- Tipo: SpotifyGetCurrentArtist
- Categoria: Integrations/Spotify/Browse
- Requisitos: Login na API do Spotify

Lê o artista da música que está tocando: gêneros, seguidores e popularidade. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a música atual na conta do Spotify.

### Argumentos

- `spotifyResult`: detalhes do primeiro artista da música atual.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Get current album

- Classe: subação
- Código: 99875
- Tipo: SpotifyGetCurrentAlbum
- Categoria: Integrations/Spotify/Browse
- Requisitos: Login na API do Spotify

Lê o álbum da música que está tocando: as músicas, o ano e a gravadora. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a música atual na conta do Spotify.

### Argumentos

- `spotifyResult`: detalhes do álbum da música atual.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.
