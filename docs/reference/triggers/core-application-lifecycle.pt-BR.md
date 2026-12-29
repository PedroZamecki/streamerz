# Core / Application Lifecycle (gatilhos)

Eventos do próprio Streamerz: iniciar e sair, cliques em toasts e mudanças nas ações e nos comandos dele. Só o evento de início dispara.

## Streamerz Started

- Classe: gatilho
- Código: 706
- Tipo: StreamerbotStarted
- Categoria: Core/Application Lifecycle
- Requisitos: nada

Inicia uma ação uma vez a cada vez que o Streamerz abre.

### Campos

Nenhum.

### Argumentos

Nenhum além dos que todo gatilho recebe: `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Uma vez a cada vez que o Streamerz abre.

## Streamerz Exiting

- Classe: gatilho
- Código: 707
- Tipo: StreamerbotExiting
- Categoria: Core/Application Lifecycle
- Requisitos: nada

Iniciaria uma ação quando o Streamerz é encerrado.

### Campos

Nenhum.

### Argumentos

Nenhum ainda.

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.

## Toast Activation

- Classe: gatilho
- Código: 708
- Tipo: ToastActivation
- Categoria: Core/Application Lifecycle
- Requisitos: uma subação Toast Notification

Inicia as ações dele quando alguém clica em um toast que Toast Notification mostrou.

### Campos

Nenhum.

### Argumentos

- `toast.id`, `toast.title`, `toast.message`, `toast.attribution`: o que o toast mostrou.
- `toast.iconPath`: o caminho do ícone; `toast.localIconPath`: o mesmo quando é um arquivo local, senão vazio.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Em um clique no toast, enquanto o Streamerz está aberto (um toast é ouvido por uma hora).

## Application Action Added

- Classe: gatilho
- Código: 9001
- Tipo: ApplicationActionAdded
- Categoria: Core/Application Lifecycle
- Requisitos: nada

Iniciaria uma ação quando uma ação é adicionada ao Streamerz.

### Campos

Nenhum.

### Argumentos

Nenhum ainda.

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.

## Application Action Updated

- Classe: gatilho
- Código: 9002
- Tipo: ApplicationActionUpdated
- Categoria: Core/Application Lifecycle
- Requisitos: nada

Iniciaria uma ação quando uma ação é mudada.

### Campos

Nenhum.

### Argumentos

Nenhum ainda.

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.

## Application Action Deleted

- Classe: gatilho
- Código: 9003
- Tipo: ApplicationActionDeleted
- Categoria: Core/Application Lifecycle
- Requisitos: nada

Iniciaria uma ação quando uma ação é apagada.

### Campos

Nenhum.

### Argumentos

Nenhum ainda.

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.

## Application Import

- Classe: gatilho
- Código: 9004
- Tipo: ApplicationImport
- Categoria: Core/Application Lifecycle
- Requisitos: nada

Iniciaria uma ação quando ações são importadas para o Streamerz.

### Campos

Nenhum.

### Argumentos

Nenhum ainda.

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.

## Application Command Added

- Classe: gatilho
- Código: 9005
- Tipo: ApplicationCommandAdded
- Categoria: Core/Application Lifecycle
- Requisitos: nada

Iniciaria uma ação quando um comando é adicionado ao Streamerz.

### Campos

Nenhum.

### Argumentos

Nenhum ainda.

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.

## Application Command Updated

- Classe: gatilho
- Código: 9006
- Tipo: ApplicationCommandUpdated
- Categoria: Core/Application Lifecycle
- Requisitos: nada

Iniciaria uma ação quando um comando é mudado.

### Campos

Nenhum.

### Argumentos

Nenhum ainda.

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.

## Application Command Deleted

- Classe: gatilho
- Código: 9007
- Tipo: ApplicationCommandDeleted
- Categoria: Core/Application Lifecycle
- Requisitos: nada

Iniciaria uma ação quando um comando é apagado.

### Campos

Nenhum.

### Argumentos

Nenhum ainda.

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.
