# Core / Logic (subações)

Subações que decidem o que roda em seguida: ramos, escolhas, repetições, números aleatórios e perguntas ao usuário.

## If/Else

- Classe: subação
- Código: 120
- Tipo: LogicIf
- Categoria: Core/Logic
- Requisitos: nada

Executa o primeiro ramo quando a comparação é verdadeira e o segundo quando é falsa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Entrada | `input` | O texto a testar. As variáveis são preenchidas primeiro. |
| Operação | `operation` | Uma entre Igual, Diferente, Contém, Correspondência Regex, Menor que, Maior que, Não existe, Igual (sem diferenciar maiúsculas), Diferente (sem diferenciar maiúsculas) e É nulo ou vazio, guardada de 0 a 9. |
| Valor | `value` | O texto com que comparar. As variáveis são preenchidas primeiro. |
| Tipo automático | `autoType` | Ligado: números são comparados como números. |

### Argumentos

Na Correspondência Regex, os grupos encontrados são acrescentados: `match[0]` para o trecho inteiro e depois uma entrada para cada grupo. Grupos com nome também entram com o nome deles.

### Observações

- Contém e as operações sem diferenciar maiúsculas ignoram maiúsculas e minúsculas. Igual e Diferente as diferenciam; para ignorar, use as versões sem diferenciar.
- Sem Tipo automático, Menor que e Maior que comparam o texto, então `10` é menor que `9`.
- Não existe verifica se há um argumento com o nome que está em Entrada. Escreva o nome do argumento com ou sem `%`. Ela não olha o texto.
- É nulo ou vazio verifica só o texto de Entrada.

## Break

- Classe: subação
- Código: 124
- Tipo: Break
- Categoria: Core/Logic
- Requisitos: nada

Para a ação inteira. Isso também para as subações Run Action que a ação iniciou em linha.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

## Switch

- Classe: subação
- Código: 127
- Tipo: LogicSwitch
- Categoria: Core/Logic
- Requisitos: nada

Executa o primeiro caso cujos valores correspondem à entrada. Se nenhum corresponder, roda o caso padrão.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Entrada | `input` | O texto a testar. As variáveis são preenchidas primeiro. |
| Tipo automático | `autoType` | Ligado: um valor de caso também corresponde quando é um número igual à entrada. |

Cada caso tem os próprios valores e uma opção de diferenciar maiúsculas.

### Argumentos

Nenhum valor definido.

### Observações

- Os casos são verificados de cima para baixo. Só o primeiro que corresponde roda.
- Sem diferenciar maiúsculas, a correspondência ignora maiúsculas e minúsculas.

## While

- Classe: subação
- Código: 128
- Tipo: LogicWhile
- Categoria: Core/Logic
- Requisitos: nada

Executa as subações dela repetidamente enquanto a comparação é verdadeira.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Entrada | `input` | O texto a testar. As variáveis são preenchidas de novo a cada volta. |
| Operação | `operation` | Uma entre Igual, Diferente, Menor que e Maior que, guardada de 0 a 3. |
| Valor | `value` | O texto com que comparar. As variáveis são preenchidas de novo a cada volta. |
| Tipo automático | `autoType` | Ligado: números são comparados como números. |
| Ignorar maiúsculas | `ignoreCase` | Ligado: os dois lados viram minúsculas antes da comparação. |

### Argumentos

Nenhum valor definido.

### Observações

- A comparação é feita antes de cada volta, então a repetição pode terminar sem nenhuma volta.
- O Streamerz deixa outros trabalhos rodarem entre as voltas. Uma repetição que nunca termina ainda mantém a ação ocupada, então acrescente um Loop Break ou garanta que a comparação mude.

## For Each

- Classe: subação
- Código: 99342
- Tipo: LogicForEach
- Categoria: Core/Logic
- Requisitos: nada

Executa as subações dela uma vez para cada item de uma lista. Quando o item é sobre um espectador do Get Recent Chat, elas rodam como esse espectador, então pontos, grupos, castigos e mensagens são dele. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Lista | `input` | Uma lista ou um objeto JSON, uma linha para cada item ou itens separados por vírgulas. Padrão `%aiAnswer%`. |
| Máximo de itens | `most` | Os demais ficam de fora. Vazio: 1000. |

### Argumentos

- `item`: o próprio item (JSON quando tem vários valores).
- `itemIndex`: qual é, começando em 1.
- `itemCount`: quantos são.
- Cada valor de um item é uma variável com o nome dele. Quando a lista é um objeto JSON: `key` e `value`.
- `user`, `userName`, `userId` e `userType`: o espectador, quando o item tem um número `viewer` de `%chatViewers%`.

### Observações

- Depois de cada item, essas variáveis voltam ao que eram. O que as próprias subações definiram permanece.
- Loop Break encerra a repetição, e Loop Continue passa para o próximo item.

## Loop Break

- Classe: subação
- Código: 129
- Tipo: LoopBreak
- Categoria: Core/Logic
- Requisitos: nada

Encerra a repetição While ou For Each em que está.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Fora de um While, encerra a lista de subações em que está. Use Break para parar a ação inteira.

## Loop Continue

- Classe: subação
- Código: 130
- Tipo: LoopContinue
- Categoria: Core/Logic
- Requisitos: nada

Pula o resto das subações da repetição nesta volta e começa a próxima volta do While ou For Each.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Fora de um While, encerra a lista de subações em que está, como o Loop Break.

## Get Random Number

- Classe: subação
- Código: 1003
- Tipo: GetRandomNumber
- Categoria: Core/Logic
- Requisitos: nada

Sorteia um número inteiro entre dois valores ou uma fração entre 0 e 1.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Tipo | `randomType` | Between ou Next Float, guardado como 0 ou 1. |
| Mínimo | `min` | O menor número inteiro. |
| Máximo | `max` | O maior número inteiro. |

### Argumentos

| Tecla | Conteúdo |
| --- | --- |
| `randomNumber` | Com Between: um número inteiro de Min a Max, incluindo os dois. |
| `randomFloat` | Com Next Float: um número de 0 até 1. |
| `randomPercent` | Com Next Float: a fração como porcentagem inteira, de 0 a 99. |

### Observações

- Se Min for maior que Max, os dois são trocados.

## Get Input

- Classe: subação
- Código: 1023
- Tipo: GetInput
- Categoria: Core/Logic
- Requisitos: nada

Pede um texto ao usuário em um diálogo da janela do Streamerz e guarda a resposta em uma variável.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Título | `title` | O título do diálogo. As variáveis são preenchidas primeiro. |
| Pergunta | `prompt` | O texto acima da caixa. As variáveis são preenchidas primeiro. |
| Texto inicial | `originalText` | O texto que já está na caixa quando ela abre. As variáveis são preenchidas primeiro. |
| Variável de saída | `outputVariable` | O argumento que recebe a resposta. Padrão `inputResult`. |
| Tipo automático | `autoTypeOutput` | Ligado: a resposta é guardada como número quando parece um. |

### Argumentos

| Tecla | Conteúdo |
| --- | --- |
| A variável de saída (`inputResult` por padrão) | O texto que o usuário digitou. Só é definido quando o usuário confirma. |
| `success` | Verdadeiro quando o usuário confirmou o diálogo. Falso quando cancelou. |

### Observações

- A ação espera até o diálogo ser fechado.
