# Streamer.bot / Remote (subações)

Envia gatilhos e sinais entre instâncias e espera um sinal chegar.

## Send Remote Trigger

- Classe: subação
- Código: 20001
- Tipo: StreamerBotRemoteInstanceSendTrigger
- Categoria: Streamer.bot/Remote
- Requisitos: nada

Envia um gatilho a uma instância. O Streamerz dispara Remote Instance Trigger aqui, então os gatilhos com instância e nome de evento correspondentes rodam. Ele também envia o gatilho aos clientes que assinam eventos do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Instância | `instanceId` | O ID da instância. Vazio significa qualquer instância. |
| Nome do evento | `eventName` | O nome do evento. Gatilhos com o mesmo nome correspondem. |
| Usar os argumentos atuais | `useArge` | Ligado: os argumentos da ação em execução vão junto com o gatilho. |
| Argumentos próprios | `customArgs` | Pares de nome e texto acrescentados aos argumentos enviados. As variáveis são preenchidas. |

### Argumentos

Nenhum valor definido.

### Observações

- Enviado por WebSocket às instâncias remotas (clientes WebSocket, página Servidores, conectados ao servidor de outra
  instância): àquela cujo ID ou nome é o da Instância, ou a todas quando está vazio ou é
  `Any`. Sem nenhuma conectada, o registro avisa e nada é enviado.
- Os argumentos enviados também levam `instanceId`, `instanceName` (o nome desta instância) e `instanceOs` (`windows` ou `linux`).
- A chave se escreve `useArge` nas configurações salvas.

## Send Remote Signal

- Classe: subação
- Código: 20002
- Tipo: StreamerBotRemoteInstanceSendSignal
- Categoria: Streamer.bot/Remote
- Requisitos: nada

Envia um sinal a uma instância. Se um Wait For Remote Signal está esperando por ele, essa ação recebe o sinal. Se nada espera, o sinal é guardado até alguém esperar.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Instância | `instanceId` | O ID da instância. Vazio significa qualquer instância. |
| Nome do sinal | `signalName` | O nome do sinal. Esperas com o mesmo nome correspondem. |
| Usar os argumentos atuais | `useArge` | Ligado: os argumentos da ação em execução vão junto com o sinal. |
| Argumentos próprios | `customArgs` | Pares de nome e texto acrescentados aos argumentos enviados. As variáveis são preenchidas. |

### Argumentos

Nenhum valor definido.

### Observações

- Enviado como o Send Remote Trigger, às mesmas instâncias.
- O sinal leva os mesmos valores `instanceId`, `instanceName` e `instanceOs` de um gatilho remoto.
- Um sinal guardado fica na memória até uma espera pegá-lo. O Streamerz não o salva em disco.

## Wait For Remote Signal

- Classe: subação
- Código: 20003
- Tipo: StreamerBotRemoteInstanceWaitForSignal
- Categoria: Streamer.bot/Remote
- Requisitos: nada

Espera um sinal com o nome informado. Um sinal já enviado e guardado é pego na hora. As ações seguintes esperam até um sinal chegar ou o tempo acabar.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Instância | `instanceId` | O ID da instância. Vazio ou `Any` recebe o sinal de qualquer instância. |
| Nome do sinal | `signalName` | O nome do sinal a esperar. |
| Sobrescrever | `overwrite` | Ligado: os valores do sinal substituem os argumentos já definidos. Desligado: eles só preenchem os que faltam. |
| Tempo limite (ms) | `timeout` | Quanto tempo esperar, em milissegundos. 0 significa 30 segundos. O máximo é 60 segundos. |

### Argumentos

- Os valores que o sinal trouxe, juntados conforme Sobrescrever.
- `hasResult`: verdadeiro quando um sinal chegou.
- `signalTimeout`: verdadeiro quando o tempo acabou.
- `instanceId` e `signalName`: definidos quando um sinal chegou.

### Observações

- Uma espera com instância vazia ou `Any` também recebe sinais enviados de qualquer instância.
