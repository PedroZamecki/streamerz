# Streamerz / Countdown (subações)

## Contagem regressiva

- Classe: subação
- Código: 99803
- Tipo: StreamerzCountdown
- Categoria: Core/Timers
- Requisitos: nada; um reset cria a contagem regressiva

Acrescenta tempo a uma contagem regressiva ou a reinicia. Esta subação própria do Streamerz não existe no
Streamer.bot. A contagem nunca passa do máximo dela.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da contagem | `clockId` | O ID da contagem regressiva. |
| Operação | `operation` | `add` ou `reset`. |
| Tempo inicial | `startMs` | O valor do reinício em milissegundos, ou uma variável como `%group.start%`. |
| Tempo máximo | `maxMs` | O tempo restante máximo em milissegundos, ou uma variável como `%group.max%`. |
| Tempo por unidade | `perUnitMs` | O tempo acrescentado por unidade, em milissegundos, ou uma variável. |
| Unidades | `units` | Um número ou uma variável, como `%donationAmount%`. |
| Moeda | `expectedCurrency` | Se definida, só o valor de doação na mesma moeda é contado. |

### Argumentos

Nenhum valor novo na ação. A etapa atualiza a contagem indicada por ID da contagem regressiva. Quando Moeda está
definida, é preciso que a moeda coincida; senão a contagem não muda.

### Exemplo

Reinicie com Tempo inicial `600000` e Tempo máximo `3600000`, depois acrescente `30000` milissegundos por unidade
com Unidades `%donationAmount%`. A contagem fica em até uma hora.
