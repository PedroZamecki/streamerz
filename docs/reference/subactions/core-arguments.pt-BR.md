# Core / Arguments (subações)

Argumentos: valores com nome que uma ação passa para as subações seguintes. Use como `%name%` em qualquer campo de texto.

## Set Argument

- Classe: subação
- Código: 123
- Tipo: Set Argument
- Categoria: Core/Arguments
- Requisitos: nada

Define um argumento. As subações depois desta podem usá-lo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome da variável | `variableName` | O nome do argumento. |
| Valor | `value` | Texto, com várias linhas. As variáveis são preenchidas primeiro. |
| Tipo automático | `autoType` | Ligado: um valor que parece um número inteiro, um decimal, `true` ou `false` é guardado com esse tipo. |

### Argumentos

Define o argumento nomeado em Nome da variável com o valor.

### Observações

- Sem Tipo automático, o valor é sempre texto.
