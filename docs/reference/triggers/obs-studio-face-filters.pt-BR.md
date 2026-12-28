# OBS Studio / Face Filters (gatilhos)

O que um rosto faz em uma câmera no OBS. Eles precisam do complemento de filtros de rosto (página Filtros de rosto). Só o nome da câmera
e qual gatilho foi chegam ao Streamerz: nenhuma imagem, nenhuma posição do rosto, nenhuma pontuação e nada sobre quem é.

## Mouth Open

- Classe: gatilho
- Código: 99774
- Tipo: ObsMouthOpen
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Dispara quando a boca se abre bem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Câmera (vazio: qualquer uma com um visual) | `sourceName` | O nome da câmera no OBS. Com um nome, essa câmera é acompanhada sempre que aparece, também sem nenhum visual ligado. Vazio: só câmeras com um visual ligado. |

### Argumentos

- `connectionId`: a conexão com o OBS.
- `sourceName`: a câmera.

### Quando

Enquanto a câmera aparece no OBS e a ação está ativa. Uma vez a cada vez: precisa terminar antes de poder disparar de novo.

## Eyebrows Raised

- Classe: gatilho
- Código: 99775
- Tipo: ObsBrowsRaised
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Dispara quando as sobrancelhas sobem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Câmera (vazio: qualquer uma com um visual) | `sourceName` | O nome da câmera no OBS. Com um nome, essa câmera é acompanhada sempre que aparece, também sem nenhum visual ligado. Vazio: só câmeras com um visual ligado. |

### Argumentos

- `connectionId`: a conexão com o OBS.
- `sourceName`: a câmera.

### Quando

Enquanto a câmera aparece no OBS e a ação está ativa. Uma vez a cada vez: precisa terminar antes de poder disparar de novo.

## Smile

- Classe: gatilho
- Código: 99776
- Tipo: ObsSmile
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Dispara quando um sorriso começa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Câmera (vazio: qualquer uma com um visual) | `sourceName` | O nome da câmera no OBS. Com um nome, essa câmera é acompanhada sempre que aparece, também sem nenhum visual ligado. Vazio: só câmeras com um visual ligado. |

### Argumentos

- `connectionId`: a conexão com o OBS.
- `sourceName`: a câmera.

### Quando

Enquanto a câmera aparece no OBS e a ação está ativa. Uma vez a cada vez: precisa terminar antes de poder disparar de novo.

## Blink

- Classe: gatilho
- Código: 99777
- Tipo: ObsBlink
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Dispara quando os dois olhos se fecham.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Câmera (vazio: qualquer uma com um visual) | `sourceName` | O nome da câmera no OBS. Com um nome, essa câmera é acompanhada sempre que aparece, também sem nenhum visual ligado. Vazio: só câmeras com um visual ligado. |

### Argumentos

- `connectionId`: a conexão com o OBS.
- `sourceName`: a câmera.

### Quando

Enquanto a câmera aparece no OBS e a ação está ativa. Uma vez a cada vez: precisa terminar antes de poder disparar de novo.

## Face Found

- Classe: gatilho
- Código: 99778
- Tipo: ObsFaceFound
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Dispara quando um rosto entra em uma imagem que não tinha nenhum.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Câmera (vazio: qualquer uma com um visual) | `sourceName` | O nome da câmera no OBS. Com um nome, essa câmera é acompanhada sempre que aparece, também sem nenhum visual ligado. Vazio: só câmeras com um visual ligado. |

### Argumentos

- `connectionId`: a conexão com o OBS.
- `sourceName`: a câmera.

### Quando

Enquanto a câmera aparece no OBS e a ação está ativa. Uma vez a cada vez: precisa terminar antes de poder disparar de novo.

## Face Lost

- Classe: gatilho
- Código: 99779
- Tipo: ObsFaceLost
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Dispara quando o último rosto some por um momento. Uma mão na frente dele por menos de um terço de segundo não conta.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Câmera (vazio: qualquer uma com um visual) | `sourceName` | O nome da câmera no OBS. Com um nome, essa câmera é acompanhada sempre que aparece, também sem nenhum visual ligado. Vazio: só câmeras com um visual ligado. |

### Argumentos

- `connectionId`: a conexão com o OBS.
- `sourceName`: a câmera.

### Quando

Enquanto a câmera aparece no OBS e a ação está ativa. Uma vez a cada vez: precisa terminar antes de poder disparar de novo.

## Wink Left

- Classe: gatilho
- Código: 99791
- Tipo: ObsWinkLeft
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Dispara quando só o olho esquerdo da pessoa se fecha.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Câmera (vazio: qualquer uma com um visual) | `sourceName` | O nome da câmera no OBS. Com um nome, essa câmera é acompanhada sempre que aparece, também sem nenhum visual ligado. Vazio: só câmeras com um visual ligado. |

### Argumentos

- `connectionId`: a conexão com o OBS.
- `sourceName`: a câmera.

### Quando

Enquanto a câmera aparece no OBS e a ação está ativa. Uma vez a cada vez: precisa terminar antes de poder disparar de novo.

## Wink Right

- Classe: gatilho
- Código: 99792
- Tipo: ObsWinkRight
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Dispara quando só o olho direito da pessoa se fecha.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Câmera (vazio: qualquer uma com um visual) | `sourceName` | O nome da câmera no OBS. Com um nome, essa câmera é acompanhada sempre que aparece, também sem nenhum visual ligado. Vazio: só câmeras com um visual ligado. |

### Argumentos

- `connectionId`: a conexão com o OBS.
- `sourceName`: a câmera.

### Quando

Enquanto a câmera aparece no OBS e a ação está ativa. Uma vez a cada vez: precisa terminar antes de poder disparar de novo.

## Kiss

- Classe: gatilho
- Código: 99793
- Tipo: ObsKiss
- Categoria: OBS Studio/Face Filters
- Requisitos: uma conexão com o OBS neste computador (Apps de live) e o complemento de filtros de rosto nele (página Filtros de rosto)

Dispara quando os lábios fazem um beijo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Câmera (vazio: qualquer uma com um visual) | `sourceName` | O nome da câmera no OBS. Com um nome, essa câmera é acompanhada sempre que aparece, também sem nenhum visual ligado. Vazio: só câmeras com um visual ligado. |

### Argumentos

- `connectionId`: a conexão com o OBS.
- `sourceName`: a câmera.

### Quando

Enquanto a câmera aparece no OBS e a ação está ativa. Uma vez a cada vez: precisa terminar antes de poder disparar de novo.
