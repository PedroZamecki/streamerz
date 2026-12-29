# Core / Text & Data (subações)

Pequenas ferramentas para texto e números: regex, transformar um texto, dividir, JSON, contadores, um filtro de tempo de recarga e durações.

## Regex Match

- Classe: subação
- Código: 99780
- Tipo: TextRegexMatch
- Categoria: Core/Text & Data
- Requisitos: nada

Procura um padrão em um texto e entrega o que achou: os grupos, por número e por nome. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Texto | `input` | O texto a processar, com até 100000 caracteres. As variáveis são preenchidas primeiro. |
| Padrão (regex) | `pattern` | O padrão, como na Correspondência Regex do If/Else (estilo .NET, sem look-behind nem referências anteriores). |
| Ignorar maiúsculas e minúsculas | `ignoreCase` | Ligado: maiúsculas e minúsculas contam como iguais. |
| Guardar o resultado em (nome da variável) | `variableName` | O nome da variável que recebe o resultado. Vazio: `match`. |

### Argumentos

- `match[0]` é a correspondência inteira (o nome da variável substitui `match`), `match[1]`... os grupos e depois uma variável para cada grupo nomeado.
- `matchFound`: verdadeiro quando houve correspondência (o nome da variável mais `Found`).
- `match.count`: quantos grupos.

### Observações

- A mesma correspondência da Correspondência Regex da subação If/Else.

## Regex Replace

- Classe: subação
- Código: 99781
- Tipo: TextRegexReplace
- Categoria: Core/Text & Data
- Requisitos: nada

Substitui o que um padrão encontra em um texto e entrega o texto novo. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Texto | `input` | O texto a processar, com até 100000 caracteres. As variáveis são preenchidas primeiro. |
| Padrão (regex) | `pattern` | O padrão, como na Correspondência Regex do If/Else (estilo .NET, sem look-behind nem referências anteriores). |
| Trocar por ($1 é o primeiro grupo) | `replacement` | O que entra no lugar do trecho encontrado. `$1` é o primeiro grupo, `${name}` um grupo nomeado. |
| Ignorar maiúsculas e minúsculas | `ignoreCase` | Ligado: maiúsculas e minúsculas contam como iguais. |
| Todas as ocorrências (desligado: a primeira) | `all` | Ligado: todas as correspondências são substituídas. Desligado: só a primeira. |
| Guardar o resultado em (nome da variável) | `variableName` | O nome da variável que recebe o resultado. Vazio: `replaced`. |

### Argumentos

- A variável indicada (padrão `replaced`) guarda o texto novo.

## Change Text

- Classe: subação
- Código: 99782
- Tipo: TextTransform
- Categoria: Core/Text & Data
- Requisitos: nada

Transforma um texto: maiúsculas, espaços, ordem, palavras, ou o mede. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Texto | `input` | O texto a processar, com até 100000 caracteres. As variáveis são preenchidas primeiro. |
| como | `how` | Maiúsculas, minúsculas, Iniciais Maiúsculas, sem espaços nas pontas, invertido, sem espaços extras, a primeira ou a última palavra, codificado para URL ou o tamanho em caracteres. |
| Guardar o resultado em (nome da variável) | `variableName` | O nome da variável que recebe o resultado. Vazio: `text`. |

### Argumentos

- A variável indicada (padrão `text`) guarda o resultado.

## Split Text

- Classe: subação
- Código: 99783
- Tipo: TextSplit
- Categoria: Core/Text & Data
- Requisitos: nada

Divide um texto em partes (uma lista digitada com vírgulas, uma por linha) e sorteia uma. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Texto | `input` | O texto a processar, com até 100000 caracteres. As variáveis são preenchidas primeiro. |
| Dividir em | `separator` | Onde dividir. Vazio: uma vírgula. `\n` é uma quebra de linha. |
| Guardar o resultado em (nome da variável) | `variableName` | O nome da variável que recebe o resultado. Vazio: `part`. |

### Argumentos

- `partCount`: quantas partes (até 200, sem as vazias).
- `part0`, `part1`...: cada parte.
- `partRandom`: uma delas, sorteada. O nome da variável substitui `part`.

## Read JSON Value

- Classe: subação
- Código: 99784
- Tipo: JsonQuery
- Categoria: Core/Text & Data
- Requisitos: nada

Lê um valor de um texto JSON pelo caminho dele. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Texto | `input` | O texto JSON, como o que Fetch URL leu. |
| Caminho (a.b[0].c) | `path` | Onde está o valor: `data.items[0].name`. Vazio: tudo. |
| Guardar o resultado em (nome da variável) | `variableName` | O nome da variável que recebe o resultado. Vazio: `json`. |

### Argumentos

- A variável indicada (padrão `json`) guarda o valor: texto como texto, número ou true ou false com o tipo, objeto ou lista como JSON.
- `jsonFound`: verdadeiro quando o caminho existe (o nome da variável mais `Found`).

## Counter

- Classe: subação
- Código: 99785
- Tipo: CounterChange
- Categoria: Core/Text & Data
- Requisitos: nada

Soma, subtrai, define ou zera um número guardado como global, em uma etapa. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do contador (uma global) | `name` | A global que guarda o número. |
| operação | `operation` | Somar, subtrair, definir como a quantia ou voltar a 0. |
| Valor | `amount` | Quanto. Vazio: 1. |
| Manter depois de reiniciar | `persisted` | Ligado: a global permanece depois de reiniciar. |
| Guardar o resultado em (nome da variável) | `variableName` | O nome da variável que recebe o resultado. Vazio: `counter`. |

### Argumentos

- A variável indicada (padrão `counter`) guarda o número novo.

### Observações

- Os gatilhos da própria global (Global Variable Updated) disparam, como quando Set Global Variable a muda.

## Cooldown Gate

- Classe: subação
- Código: 99786
- Tipo: CooldownGate
- Categoria: Core/Text & Data
- Requisitos: nada

Deixa uma ação passar de vez em quando: na primeira vez ela passa, e no resto do tempo interrompe a ação. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do portão | `key` | O nome do filtro. Dois filtros com o mesmo nome são o mesmo filtro. |
| Duração | `duration` | Quanto tempo ele fica fechado depois que um passa. |
| Cada pessoa tem o seu | `perUser` | Ligado: cada pessoa tem um filtro próprio (por `%userId%`). |

### Argumentos

- `cooldownLeft`: os segundos até abrir (0 quando deixou este passar).

### Observações

- Ele para a ação inteira, como o Break, então coloque-o primeiro.
- Os filtros ficam na memória: reiniciar abre todos.

## Format Duration

- Classe: subação
- Código: 99787
- Tipo: FormatDuration
- Categoria: Core/Text & Data
- Requisitos: nada

Escreve um número de segundos como tempo: um relógio, curto ou por extenso. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Segundos | `seconds` | Um número de segundos. |
| estilo | `style` | `1:02:03`, `1h 2m 3s` ou `1 hour, 2 minutes, 3 seconds`. |
| Guardar o resultado em (nome da variável) | `variableName` | O nome da variável que recebe o resultado. Vazio: `duration`. |

### Argumentos

- A variável indicada (padrão `duration`) guarda o texto.

## List

- Classe: subação
- Código: 99788
- Tipo: ListChange
- Categoria: Core/Text & Data
- Requisitos: nada

Mantém uma lista em uma global e trabalha nela em uma etapa: adicionar, remover, verificar, sortear um item ou juntar todos. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome da lista (uma global) | `name` | A global que guarda a lista. |
| operação | `operation` | Adicionar, remover, verificar se tem, pegar o item de uma posição, sortear um, contar, esvaziar, tirar o primeiro ou pegar todos. |
| Item (uma posição a partir de 0, ou um separador para todos) | `value` | O item a adicionar, remover ou procurar; a posição a pegar (a partir de 0, negativa a partir do fim); ou o que vai entre todos (vazio: uma vírgula). |
| Manter depois de reiniciar | `persisted` | Ligado: a global permanece depois de reiniciar. |
| Guardar o resultado em (nome da variável) | `variableName` | O nome da variável que recebe o resultado. Vazio: `list`. |

### Argumentos

- A variável indicada (padrão `list`) guarda o item achado, removido ou tirado, a contagem ou todos eles.
- `listFound`: verdadeiro quando havia algo a entregar (o nome da variável mais `Found`).
- `listCount`: quantos itens a lista tem agora (o nome da variável mais `Count`).

### Observações

- Remover e verificar comparam sem diferenciar maiúsculas, então `Ana` encontra `ana`.
- Uma lista guarda até 1000 itens: os mais antigos saem primeiro.

