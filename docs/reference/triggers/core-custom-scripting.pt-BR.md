# Core / Custom & Scripting (gatilhos)

Gatilhos para eventos personalizados, execuções de teste, eventos crus de ações e requisições enviadas ao servidor WebSocket do Streamerz.

## Custom

- Classe: gatilho
- Código: 1
- Tipo: Custom
- Categoria: Core/Custom & Scripting
- Requisitos: nada

Pensado para eventos personalizados. O Streamerz ainda não o dispara.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Nunca, por enquanto.

### Observações

- O Streamerz ainda não dispara isto.
- Eventos personalizados usam o gatilho Custom Event (código 18001).

## Test

- Classe: gatilho
- Código: 702
- Tipo: Test
- Categoria: Core/Custom & Scripting
- Requisitos: nada

Executa uma ação como teste.

### Campos

Nenhum.

### Argumentos

- `isTest`: verdadeiro.
- `triggerName`: `Test`.
- `triggerCategory`: `Core`.
- `eventSource`: `streamerbot`.

### Quando

Quando você pressiona Teste na ação, na lista de Ações.

### Observações

- A lista de gatilhos também tem um teste que executa a ação com os argumentos que você digitar, como esse gatilho os passaria.

## Raw Action

- Classe: gatilho
- Código: 801
- Tipo: RawAction
- Categoria: Core/Custom & Scripting
- Requisitos: nada

O evento cru de uma ação começando. Clientes WebSocket o recebem; nenhuma ação é iniciada por ele.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Nunca, por enquanto.

### Observações

- O Streamerz ainda não dispara isto.
- Clientes WebSocket que assinam os eventos `Raw` recebem um evento `Action` quando uma ação começa.

## Raw Sub Action

- Classe: gatilho
- Código: 802
- Tipo: RawSubAction
- Categoria: Core/Custom & Scripting
- Requisitos: nada

O evento cru de uma subação prestes a rodar. Clientes WebSocket o recebem; nenhuma ação é iniciada por ele.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Nunca, por enquanto.

### Observações

- O Streamerz ainda não dispara isto.
- Clientes WebSocket que assinam os eventos `Raw` recebem um evento `SubAction` antes de cada subação rodar. Grupos e os contêineres If/Else e Switch ficam de fora.

## Raw Action Completed

- Classe: gatilho
- Código: 806
- Tipo: RawActionCompleted
- Categoria: Core/Custom & Scripting
- Requisitos: nada

O evento cru de uma ação que terminou. Clientes WebSocket o recebem; nenhuma ação é iniciada por ele.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Nunca, por enquanto.

### Observações

- O Streamerz ainda não dispara isto.
- Clientes WebSocket que assinam os eventos `Raw` recebem um evento `ActionCompleted` quando uma ação termina, com a duração, o começo e o fim e os argumentos.

## Custom Event

- Classe: gatilho
- Código: 18001
- Tipo: CustomEvent
- Categoria: Core/Custom & Scripting
- Requisitos: nada

Dispara quando uma subação Custom Event Trigger roda com este nome de evento.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do evento | `eventName` | O nome de evento a corresponder. Vazio corresponde a qualquer nome. |

### Argumentos

Os argumentos da ação que rodou a subação Custom Event Trigger, quando essa subação tem `useArgs` ligado. Senão, nenhum.

### Quando

Cada vez que uma ação roda uma subação Custom Event Trigger cujo nome de evento é o `eventName` deste gatilho, ou qualquer nome quando `eventName` está vazio. O nome de evento da subação é preenchido com variáveis primeiro.

### Observações

- Os nomes precisam coincidir exatamente, com as mesmas maiúsculas e minúsculas.

## Custom Code Event

- Classe: gatilho
- Código: 18002
- Tipo: CustomCodeEvent
- Categoria: Core/Custom & Scripting
- Requisitos: um cliente WebSocket conectado ao Streamerz

Dispara quando um cliente WebSocket envia uma requisição `ExecuteCodeTrigger` com o nome deste gatilho.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do gatilho | `triggerName` | O nome a corresponder, como a requisição envia. |

### Argumentos

O objeto `args` enviado com a requisição, como está.

### Quando

Cada vez que chega uma requisição `ExecuteCodeTrigger` com um `triggerName` igual ao nome deste gatilho.

### Observações

- Só rodam as ações disparadas pelo nome. O Streamerz não executa gatilhos de código C#.
