# Core / Globals (gatilhos)

Gatilhos para variáveis globais criadas, mudadas ou apagadas. As globais valem para todos, e as globais de usuário são guardadas por usuário.

## Global Variable Updated

- Classe: gatilho
- Código: 709
- Tipo: GlobalVariableUpdated
- Categoria: Core/Globals
- Requisitos: nada

Inicia uma ação quando uma variável global que já tem valor é escrita.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Variável (nenhuma: qualquer) | `variableName` | O nome da variável. Vazio corresponde a qualquer uma. |
| Salva | `persisted` | Qualquer, Persistida ou Temporária. Qualquer corresponde aos dois tipos. |

### Argumentos

- `global.name`: o nome da variável.
- `global.persisted`: verdadeiro para uma variável persistida, falso para uma temporária.
- `global.lastWrite`: quando a variável foi escrita.
- `global.value`: o novo valor.
- `global.newValue`: o novo valor.
- `global.oldValue`: o valor antes da escrita.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que uma variável global que já tinha valor é escrita. O valor não precisa mudar.

## User Global Variable Updated

- Classe: gatilho
- Código: 710
- Tipo: UserGlobalVariableUpdated
- Categoria: Core/Globals
- Requisitos: nada

Inicia uma ação quando uma variável global de usuário que já tem valor é escrita para um usuário.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Variável (nenhuma: qualquer) | `variableName` | O nome da variável. Vazio corresponde a qualquer uma. |
| Salva | `persisted` | Qualquer, Persistida ou Temporária. Qualquer corresponde aos dois tipos. |
| Login do usuário (nenhum: qualquer) | `userLogon` | O login do usuário. Vazio corresponde a qualquer um. |
| Plataforma (nenhuma: qualquer) | `platform` | A plataforma do usuário. Vazio corresponde a qualquer uma. |

### Argumentos

- `global.name`: o nome da variável.
- `global.persisted`: verdadeiro para uma variável persistida, falso para uma temporária.
- `global.lastWrite`: quando a variável foi escrita.
- `global.newValue`: o novo valor.
- `global.oldValue`: o valor antes da escrita.
- `user`, `userName`, `userId` e `userType`: o usuário, quando a ação que escreveu o valor os tinha.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que uma variável global de usuário que já tinha valor é escrita para um usuário que passa nos filtros.

### Observações

- Os argumentos de usuário vêm da ação que escreveu o valor. Eles faltam quando essa ação não tinha usuário.

## Global Variable Created

- Classe: gatilho
- Código: 711
- Tipo: GlobalVariableCreated
- Categoria: Core/Globals
- Requisitos: nada

Inicia uma ação quando uma variável global recebe valor pela primeira vez.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Variável (nenhuma: qualquer) | `variableName` | O nome da variável. Vazio corresponde a qualquer uma. |
| Salva | `persisted` | Qualquer, Persistida ou Temporária. Qualquer corresponde aos dois tipos. |

### Argumentos

- `global.name`: o nome da variável.
- `global.persisted`: verdadeiro para uma variável persistida, falso para uma temporária.
- `global.lastWrite`: quando a variável foi escrita.
- `global.value`: o novo valor.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que uma variável global que não tinha valor recebe um.

### Observações

- Variáveis globais de usuário não disparam este gatilho. Elas disparam User Global Variable Updated.

## Global Variable Deleted

- Classe: gatilho
- Código: 712
- Tipo: GlobalVariableDeleted
- Categoria: Core/Globals
- Requisitos: nada

Inicia uma ação quando uma variável global é apagada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Variável (nenhuma: qualquer) | `variableName` | O nome da variável. Vazio corresponde a qualquer uma. |
| Salva | `persisted` | Qualquer, Persistida ou Temporária. Qualquer corresponde aos dois tipos. |

### Argumentos

- `global.name`: o nome da variável.
- `global.value`: o valor que ela tinha antes de ser apagada.
- `global.persisted`: verdadeiro para uma variável persistida, falso para uma temporária.
- `global.lastWrite`: quando a variável foi apagada.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que uma variável que tinha valor é apagada na página Globais.
