# OBS Studio / Face Filters (subações)

Visuais que seguem o rosto em uma câmera no OBS: chapéus, óculos, maquiagem, efeitos e suas próprias imagens. Elas precisam do
complemento de filtros de rosto. A página **Filtros de rosto** mostra todas e instala o complemento.

## Set Face Filter

- Classe: subação
- Código: 99770
- Tipo: ObsSetFaceFilter
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Coloca um visual ou uma imagem no rosto, até ser tirado. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | A conexão com o OBS a usar, neste computador. Vazio: a que está conectada. |
| Câmera (vazio: a que está em uso) | `sourceName` | O nome da câmera no OBS. Vazio: a que tem um visual ligado, senão a escolhida na página Filtros de rosto. |
| Visual | `look` | Um visual da galeria (`cat`, `top_hat`), pelo ID ou pelo nome na tela, um importado no OBS, um seu ou vários separados por vírgulas. Uma expressão também funciona, então um espectador pode escolher: `%rawInput%`. |
| Tirar os outros | `alone` | Tira todo o resto. Sem isso, um visual entra no lugar de outro do mesmo grupo (um chapéu por um chapéu), e o resto continua. |
| Ou um arquivo de imagem | `file` | O caminho completo de uma imagem deste computador, no lugar de um visual. |
| Lugar | `place` | Onde a imagem vai: forehead, brows, eyes, eye, nose, lip, mouth, chin, cheek, ear, temple, brow, corner ou jaw. Vazio: o nariz. |
| Tamanho | `size` | Porcentagem, de 10 a 300. Vazio: 100. |
| Para a direita | `x` | Em centésimos da distância entre os olhos, de -200 a 200. Vazio: 0. |
| Para cima | `y` | O mesmo, para cima. Vazio: 0. |
| Giro | `angle` | Graus no sentido horário, de -180 a 180. Vazio: 0. |
| Opacidade | `opacity` | Porcentagem, de 0 a 100. Vazio: 100. |
| Cor | `color` | Como #rrggbb, para os visuais que têm uma parte que aceita cor. Vazio: como foi desenhado. |

### Argumentos

- `faceFilters`: os nomes do que está ligado depois da etapa, separados por vírgulas.

## Remove Face Filter

- Classe: subação
- Código: 99771
- Tipo: ObsRemoveFaceFilter
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Tira um visual, ou todos. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | A conexão com o OBS a usar, neste computador. Vazio: a que está conectada. |
| Câmera (vazio: a que está em uso) | `sourceName` | O nome da câmera no OBS. Vazio: a que tem um visual ligado, senão a escolhida na página Filtros de rosto. |
| Visual (vazio: todos) | `look` | O visual a tirar. Vazio: tudo. |

### Argumentos

- `faceFilters`: os nomes do que está ligado depois da etapa, separados por vírgulas.

## Next Face Filter

- Classe: subação
- Código: 99772
- Tipo: ObsNextFaceFilter
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Passa para o próximo visual da galeria e volta ao primeiro depois do último. Tira os outros. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | A conexão com o OBS a usar, neste computador. Vazio: a que está conectada. |
| Câmera (vazio: a que está em uso) | `sourceName` | O nome da câmera no OBS. Vazio: a que tem um visual ligado, senão a escolhida na página Filtros de rosto. |
| Grupo (vazio: todos os visuais) | `group` | Passa só por um grupo: animals, hats, glasses, makeup, paint, magic, shape, season ou colour. |

### Argumentos

- `faceFilters`: os nomes do que está ligado depois da etapa, separados por vírgulas.

## Show Face Filter For

- Classe: subação
- Código: 99773
- Tipo: ObsShowFaceFilterFor
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Coloca um visual ou uma imagem por alguns segundos, por cima do que já está. O OBS o tira, mesmo com o Streamerz fechado. A ação segue na hora. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | A conexão com o OBS a usar, neste computador. Vazio: a que está conectada. |
| Câmera (vazio: a que está em uso) | `sourceName` | O nome da câmera no OBS. Vazio: a que tem um visual ligado, senão a escolhida na página Filtros de rosto. |
| Visual | `look` | Um visual da galeria (`cat`, `top_hat`), pelo ID ou pelo nome na tela, um importado no OBS, um seu ou vários separados por vírgulas. Uma expressão também funciona, então um espectador pode escolher: `%rawInput%`. |
| Segundos (1 a 3600) | `seconds` | Por quanto tempo. Sem um número válido, nada é colocado. |
| Ou um arquivo de imagem | `file` | O caminho completo de uma imagem deste computador, no lugar de um visual. |
| Lugar | `place` | Onde a imagem vai: forehead, brows, eyes, eye, nose, lip, mouth, chin, cheek, ear, temple, brow, corner ou jaw. Vazio: o nariz. |
| Tamanho | `size` | Porcentagem, de 10 a 300. Vazio: 100. |
| Para a direita | `x` | Em centésimos da distância entre os olhos, de -200 a 200. Vazio: 0. |
| Para cima | `y` | O mesmo, para cima. Vazio: 0. |
| Giro | `angle` | Graus no sentido horário, de -180 a 180. Vazio: 0. |
| Opacidade | `opacity` | Porcentagem, de 0 a 100. Vazio: 100. |
| Cor | `color` | Como #rrggbb, para os visuais que têm uma parte que aceita cor. Vazio: como foi desenhado. |

### Argumentos

- `faceFilters`: os nomes do que está ligado depois da etapa, separados por vírgulas.

## Play Face Effect

- Classe: subação
- Código: 99794
- Tipo: ObsPlayFaceEffect
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Toca uma vez um efeito com tempo no rosto (um martelo que faz BONK, uma torta), e ele sai sozinho. A ação segue na hora. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | A conexão com o OBS a usar, neste computador. Vazio: a que está conectada. |
| Câmera (vazio: a que está em uso) | `sourceName` | O nome da câmera no OBS. Vazio: a que tem um visual ligado, senão a escolhida na página Filtros de rosto. |
| Efeito | `effect` | Um efeito do complemento (`bonk`, `duck`, `pie`, `abduct`, `tomato`), um importado no OBS (`obs_NAME`) ou um seu (`own:NAME`). Uma expressão também funciona, então um espectador pode escolher: `%rawInput%`. |
| Tamanho | `size` | Porcentagem, de 10 a 300. Vazio: 100. |
| Velocidade | `speed` | Porcentagem, de 25 a 400. Vazio: 100. |

### Argumentos

Nenhum valor definido.

## Stop Face Effect

- Classe: subação
- Código: 99795
- Tipo: ObsStopFaceEffect
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Encerra o efeito que está tocando em uma câmera. Os visuais continuam. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | A conexão com o OBS a usar, neste computador. Vazio: a que está conectada. |
| Câmera (vazio: a que está em uso) | `sourceName` | O nome da câmera no OBS. Vazio: a que tem um visual ligado, senão a escolhida na página Filtros de rosto. |

### Argumentos

Nenhum valor definido.
