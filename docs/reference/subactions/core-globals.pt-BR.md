# Core / Globals (subações)

Variáveis globais: valores que ficam definidos para todas as ações, salvos com as configurações ou mantidos só até o Streamerz fechar.

## Global (Get)

- Classe: subação
- Código: 121
- Tipo: Global (Get)
- Categoria: Core/Globals
- Requisitos: nada

Lê uma variável global para um argumento. Origem escolhe de quem é a variável: a global, a do usuário que executou a ação ou a do usuário alvo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Fonte | `source` | 0 Global, 1 Usuário, 2 Usuário alvo. |
| Nome da variável | `variableName` | O nome da variável a ler. |
| Salva | `persisted` | Ligado: a variável salva. Desligado: a temporária. |
| Variável de destino | `destinationVariable` | O nome do argumento que recebe o valor. |
| Valor padrão | `defaultValue` | Texto. Usado quando a variável não está definida. |

### Argumentos

Acrescenta o argumento indicado em `destinationVariable`, com o valor lido. Ele é nulo quando a variável não está definida (e não há padrão) ou quando o usuário é desconhecido.

### Observações

- Um valor padrão é salvo como o valor da variável quando é usado, então a próxima leitura o encontra. Um número, `true` ou `false` é guardado com esse tipo.
- Para um usuário ou o usuário alvo, o usuário precisa estar nos argumentos da ação (o gatilho o fornece). Quando não está, o argumento de destino é nulo.

## Global (Set)

- Classe: subação
- Código: 122
- Tipo: Global (Set)
- Categoria: Core/Globals
- Requisitos: nada

Define uma variável global com um valor, soma ou subtrai um número dela ou a remove. Destino escolhe de quem é a variável, do mesmo jeito que em Global (Get).

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Destino | `destination` | 0 Global, 1 Usuário, 2 Usuário alvo. |
| Nome da variável | `variableName` | O nome da variável a mudar. |
| Salva | `persisted` | Ligado: salva com as configurações. Desligado: mantida até o Streamerz fechar. |
| Definir | `source` | 0 Valor, 1 Incrementar, 2 Decrementar, 3 Remover. |
| Valor | `value` | O texto a definir ou o número a somar ou subtrair. As variáveis são preenchidas primeiro. |
| Tipo automático | `autoType` | Ligado: um valor que parece um número, `true` ou `false` é guardado com esse tipo. |

### Argumentos

Nenhum valor definido.

### Observações

- Incrementar e Decrementar precisam de um número em Valor. Sem isso, nada muda.
- Remover apaga a variável.
- Toda mudança dispara o gatilho de atualização da variável, mesmo quando o valor continua igual. Remover uma variável que não está definida não faz nada.
- Quando o usuário ou o usuário alvo é desconhecido, nada é definido.

## Clear Non-Persisted Globals

- Classe: subação
- Código: 125
- Tipo: Clear Non-Persisted Globals
- Categoria: Core/Globals
- Requisitos: nada

Esquece todas as variáveis globais temporárias, as que não são persistidas.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Só as globais são apagadas. Use Clear Non-Persisted User Globals para as de usuário.

## Clear Non-Persisted User Globals

- Classe: subação
- Código: 126
- Tipo: Clear Non-Persisted User Globals
- Categoria: Core/Globals
- Requisitos: nada

Esquece todas as variáveis de usuário temporárias, as que não são persistidas, de todos os usuários.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Variáveis de usuário salvas são mantidas. As globais não são afetadas (veja Clear Non-Persisted Globals).
