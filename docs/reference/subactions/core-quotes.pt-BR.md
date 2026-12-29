# Core / Quotes (subações)

O banco de frases (quotes): o Streamerz guarda as frases, então elas não precisam de login em nenhuma plataforma.

## Get Quote

- Classe: subação
- Código: 1000
- Tipo: GetQuote
- Categoria: Core/Quotes
- Requisitos: nada

Pega uma frase do banco, aleatória ou pelo ID.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Tipo | `quoteType` | `0` para uma frase aleatória (o padrão), `1` para uma frase específica. |
| ID da citação (Específica) | `quoteId` | Um número inteiro. Usado quando o tipo é `1`. |

### Argumentos

Quando uma frase é encontrada:

- `quoteId`, `quote` (o texto), `quoteUser`, `quoteUserId`, `quotePlatform` e `quoteGame`: os dados da frase.
- `quoteTimestamp`: o momento em que foi adicionada.
- `quoteTime`: o dia em que foi adicionada.

### Observações

- Sem frases no banco, ou quando o ID não é encontrado, nenhum argumento de frase é acrescentado.

## Get Quote Count

- Classe: subação
- Código: 1035
- Tipo: GetQuoteCount
- Categoria: Core/Quotes
- Requisitos: nada

Conta as frases do banco.

### Campos

Nenhum.

### Argumentos

- `quoteCount`: o número de frases.

## Delete Quote

- Classe: subação
- Código: 1036
- Tipo: DeleteQuote
- Categoria: Core/Quotes
- Requisitos: nada

Apaga a frase com o ID informado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da citação | `quoteId` | Um número inteiro. |

### Argumentos

- `success`: verdadeiro quando a frase foi apagada, falso quando nenhuma tem esse ID.
- `quoteId`: o ID da frase apagada (só quando ela foi apagada).
- `error`: por que falhou (só quando nenhuma frase tem esse ID).

## Add Quote

- Classe: subação
- Código: 1037
- Tipo: AddQuote
- Categoria: Core/Quotes
- Requisitos: nada

Adiciona uma frase ao banco.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Citação | `quoteVariable` | O texto da frase. As variáveis são preenchidas primeiro. |

### Argumentos

- `success`: verdadeiro.
- Os dados da frase, os mesmos de Get Quote (`quoteId`, `quote`, `quoteUser` e assim por diante).

### Observações

- O autor da frase é o usuário que causou a ação, quando há um. Caso contrário, é o streamer.
- Adicionar uma frase dispara o gatilho Quote Added.
