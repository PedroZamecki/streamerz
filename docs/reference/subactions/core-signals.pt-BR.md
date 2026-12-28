# Core / Signals (subações)

Sinais locais passam um nome e um conjunto de argumentos de uma ação para outra dentro do Streamerz.

## Send Local Signal

- Classe: subação
- Código: 1031
- Tipo: SendLocalSignal
- Categoria: Core/Signals
- Requisitos: nada

Envia um sinal pelo nome. Cada execução que espera por ele (Wait For Local Signal) recebe o sinal. Se nada está esperando e Guardar se ninguém esperar está ligado, o sinal é guardado para a próxima espera.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Sinal | `signalName` | O nome do sinal. |
| Enviar os argumentos | `useArge` | Ligado: envia os argumentos desta execução com o sinal. |
| Argumentos (nome=valor) | `customArgs` | Valores extras enviados com o sinal. As variáveis deles são preenchidas. |
| Pôr na fila se ninguém espera | `queueSignal` | Ligado: guarda o sinal até uma espera pegá-lo. |

### Argumentos

Nenhum valor definido.

### Observações

- A chave de Enviar os argumentos é `useArge`, como é salva.
- Os sinais guardados são pegos na ordem em que foram enviados. Cada espera pega um.

## Wait For Local Signal

- Classe: subação
- Código: 1032
- Tipo: WaitForLocalSignal
- Categoria: Core/Signals
- Requisitos: nada

Espera um sinal enviado com Send Local Signal. Se há um sinal guardado, ele é pego na hora. Senão, a execução espera até o tempo limite.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Sinal | `signalName` | O nome do sinal a esperar. |
| Sobrescrever argumentos | `overwrite` | Ligado: os argumentos do sinal substituem os já definidos. Desligado: eles só acrescentam nomes ainda não definidos. |
| Tempo limite (ms) | `timeout` | Quanto tempo esperar, em milissegundos. Em branco ou acima de 30000 significa 30 segundos. |

### Argumentos

- `signalName`: o nome do sinal esperado.
- `signalTimeout`: verdadeiro quando a espera acabou antes de um sinal chegar.
- `hasResult`: verdadeiro quando um sinal foi recebido.
- Todos os argumentos que o sinal trouxe, acrescentados quando ele chega. Com Sobrescrever argumentos desligado, os já definidos são mantidos.

### Observações

- Quando a espera acaba, um aviso vai para o registro.
- Um tempo limite de 0 significa 30 segundos, e um maior é reduzido para 30 segundos.
