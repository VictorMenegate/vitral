# Vitral: un ADE de código abierto para agentes de IA que programan

> English: [README.md](README.md) · Português: [README.pt-BR.md](README.pt-BR.md) · Manual: [English](docs/MANUAL.en.md), [Português](LEIA-ME.md)

**Vitral es un ADE, un Entorno de Desarrollo Agéntico** (Agentic Development Environment). Es una
app de escritorio hecha alrededor de los agentes de IA que programan, y no alrededor de un editor de
texto: los agentes escriben el código, y tú diriges, revisas y apruebas. Ejecuta varios agentes al
mismo tiempo, lado a lado, cada uno trabajando directamente en una carpeta de tu computadora. Mira
cada comando y cada edición que hacen. Deja que una conversación siga sola hasta terminar, o que
divida el trabajo con otras. Arma un equipo de bots que se pasan el trabajo entre ellos, ejecuta
flujos de varias etapas, deja que los agentes usen un navegador integrado y habla en vez de escribir.

Gratuito y de código abierto (MIT). Linux y Windows, con una
[app para Android](#tus-conversaciones-en-el-móvil) para continuar tus conversaciones desde cualquier
lugar. Interfaz en español, inglés y portugués.

**Funciona con los agentes que ya usas:** Claude Code, Codex CLI, Gemini (Antigravity CLI), GitHub
Copilot CLI, Cursor Agent, OpenCode, Qwen Code, Kimi y Grok. Vitral usa el inicio de sesión y el
plan de cada agente, así que **no hay clave de API que pegar**.

![La ventana de Vitral: la lista de conversaciones a la izquierda, con lo que te espera arriba, y una conversación abierta con un plan, un bloque de código y la caja de mensaje](docs/imagens/conversa.png)

## Por qué un ADE

Un IDE está hecho para una persona que escribe código. Un ADE está hecho para agentes que escriben
código mientras tú supervisas. La unidad de trabajo deja de ser el archivo y pasa a ser la
conversación con un agente, y lo que necesitas cambia con ella: un lugar para todas las sesiones de
los agentes, lo que te espera arriba, permisos que puedes leer antes de permitir, revisar y deshacer
lo que cambió, límites del plan que no detienen el trabajo, y agentes que trabajan juntos. Eso es
Vitral.

## Qué hace

### Varios agentes en paralelo

- **Una lista con todas las conversaciones.** Lo que te necesita (un permiso, un plan, una parada,
  un error, una respuesta nueva) y lo que se está ejecutando van arriba, después las fijadas,
  después el resto. Ctrl+K busca en los títulos, los mensajes y las carpetas.
- **Cada conversación trabaja directamente en una carpeta.** El agente se ejecuta en tu carpeta,
  como en una terminal: sin copia y sin paso de unir. **Conversación en otra carpeta…** ofrece las
  carpetas que ya tienen conversaciones, cualquier carpeta de tu computadora o **Sin carpeta**, solo
  para conversar.
- **Lado a lado.** Hasta 4 conversaciones en paneles, cada panel con pestañas. Arrastra una
  conversación al centro de un panel para que sea una pestaña, o al borde para abrirla al lado.
- **Cambia de agente a mitad de la conversación.** Elige el modelo de otro agente y la conversación
  pasa a él con lo que ya se dijo. Un segundo agente puede revisar cada edición automáticamente.
- **Trae tu historial.** Las sesiones de Claude Code de la terminal y de la extensión de VS Code se
  vuelven conversaciones, con su historial, en su propia carpeta.

### Ver y controlar lo que hacen los agentes

- **El rastro completo de cada respuesta.** El trabajo se pliega en una línea ("Trabajó 6 min · 13
  comandos · editó carrito.py") que abre cada comando, edición y subagente, con tokens y tiempo.
- **Permisos a la vista.** Cada pedido es una tarjeta con el comando completo. Lo que tiene una
  parte riesgosa (`rm -rf`, `sudo`, `| sh`) pide mantener presionado el botón antes de permitir.
- **Revisar y deshacer.** El panel **Detalles** muestra lo que editó la conversación y, en **En la
  carpeta**, todo lo que git ve cambiado, con el diff y un **Deshacer** por archivo. **Devolver los
  archivos**, en uno de tus mensajes, deja de nuevo lo que el agente cambió desde entonces.
- **Imágenes en la respuesta.** Pide ver una imagen y el agente la muestra en la conversación, de tu
  computadora o de internet; un clic la abre en grande. La de internet espera tu **Mostrar**, a menos
  que ya hayas permitido el sitio.
- **Los límites del plan no detienen el trabajo.** En el límite de una cuenta, la conversación
  sigue en otra cuenta, o repite el pedido sola cuando el límite se renueva.

### Trabajo que llega hasta el final

Nada de esto empieza solo: lo activas en el "…" de la caja, o lo pides en el mensaje.

- **Hasta terminar.** La conversación mantiene una lista de lo que falta y sigue sola hasta cerrar
  todo, incluso con la pestaña cerrada, después de que el plan se renueve o de que Vitral vuelva a
  abrirse. Cuando se detiene, dice por qué.
- **Listo con prueba.** Cada punto se cierra con una prueba: Vitral revisa si el comando se ejecutó y
  pasó, o si el archivo existe, y otro agente revisa toda la lista antes del final. Lo que faltó
  vuelve a quien lo hizo.
- **Frentes.** Pide dividir el trabajo, y la conversación abre otras, cada una con su pedido y lo que
  cuenta como listo. Trabajan de a dos (eliges de 1 a 4), nunca dos escribiendo en la misma carpeta,
  y el resultado vuelve en un solo mensaje.
- **Memoria entre conversaciones.** Los agentes buscan en lo que ya se conversó cuando lo necesitan, y
  Codex, Gemini y los demás también saben dónde está la memoria del proyecto. Cuando se llena o le
  quedan notas sueltas, **Ordenar** propone qué juntar y qué quitar, con una copia guardada antes.

### Bots, canales y flujos

- **Bots.** Cada bot tiene un nombre, instrucciones, un modelo de IA, una carpeta, su propia memoria
  y una cara que muestra si está trabajando, esperándote o atascado. Un bot le pide ayuda a otro y
  espera la respuesta, o crea bots y flujos nuevos cuando se lo pides.
- **IA de reserva.** Cuando el plan de un bot llega al límite, pasa a la siguiente IA de su lista y
  vuelve solo cuando el plan se renueva.
- **Canales.** Una conversación con varios bots: `@nombre` le habla a uno; sin nombrar a nadie, el
  líder del canal responde o le pasa el trabajo a un compañero.
- **Flujos.** Etapas en secuencia, cada una de un bot, con tu aprobación antes de una etapa, etapas
  que corren juntas, condiciones, campos que la respuesta debe traer, una hora del día o un
  intervalo, y un disparador desde la línea de comandos: `vitral --fluxo "Informe" "pedido 42"`. La
  ejecución que falló continúa desde la etapa en que se detuvo, y el historial guarda las últimas.

![Un canal con tres bots, cada uno con su cara: preguntas qué falta para un lanzamiento, el bot líder le pasa el trabajo al redactor y al revisor, y sus respuestas vuelven al canal](docs/imagens/bots-canal.png)

![Un flujo dibujado como un tablero: el disparador programado para los lunes a las 8 y, debajo, dos etapas que se ejecutan juntas, lado a lado, cada una con su bot, su pedido, una condición, los campos que debe traer su respuesta y su última respuesta](docs/imagens/fluxo.png)

![La creación de un bot: una cara grande con un color para elegir, el nombre, el rol, lo que hace, la IA y plantillas listas abajo](docs/imagens/bot-novo.png)

![La configuración de un bot: su cara y color, nombre, rol e instrucciones, y el grupo Cerebro con la IA y una IA de reserva](docs/imagens/ia-do-bot.png)

### Un navegador para los agentes

Los agentes abren páginas, las leen, hacen clic y llenan formularios en un navegador dentro de
Vitral. El panel derecho muestra en miniatura las páginas que abrieron, con lo que cada agente
hace en la suya; un clic en una y el navegador ocupa toda la ventana, con la página a tamaño real,
las pestañas de los agentes arriba y una caja para hablar con el agente abajo. El navegador es del
agente: puedes hacer clic y escribir en la misma página, y la dirección que abres en su pestaña él
la ve y la usa. La conversación avisa cuando su agente abrió una página, con una miniatura y lo que
está haciendo en ella. Cada sitio pide tu permiso, las direcciones de la red de tu propia máquina
nunca se abren, y lo que dice una página llega al agente marcado como texto de terceros. Cuando solo
tú puedes seguir (una contraseña, un código, un CAPTCHA), el agente lo pide, el navegador pasa al
frente y lo que escribes nunca pasa por el modelo. Necesita un navegador basado en Chromium
instalado (Chrome, Chromium, Edge, Brave o Helium); en Linux, Vitral habla con él por un canal
privado, sin ningún puerto abierto.

![La conversación de un bot a la izquierda y, en el panel derecho, la página que abrió en miniatura: el pago de una tienda donde aplicó un código de descuento](docs/imagens/navegador.png)

### Tus conversaciones en el móvil

La app para Android muestra las conversaciones de tu computadora y las continúa desde cualquier
lugar, con la computadora encendida. Lee la respuesta y el trabajo que hay detrás, responde con una
foto o un archivo, permite o niega un pedido, aprueba un plan, detén, o empieza una conversación en
una de tus carpetas. Te avisa cuando una conversación termina o te necesita, con **Permitir** y
**Denegar** en el propio aviso.

Actívala en **Configuración › Móvil** y lee el código. No hay cuenta ni servidor nuestro: el móvil y la
computadora hablan directamente cuando las redes lo permiten, y por un relay público de
[iroh](https://github.com/n0-computer/iroh) cuando no. Lo que pasa entre los dos va cifrado de extremo
a extremo; el relay solo ve las direcciones IP, los horarios y el volumen. Con ella activada, cerrar
la ventana no detiene Vitral, y el móvil sigue encontrando la computadora.

![La app para Android: la lista de conversaciones con lo que se está ejecutando y lo que te espera, una conversación abierta con el trabajo plegado en una línea, y un pedido de permiso con Permitir y Denegar](docs/imagens/celular.png)

### Voz

Haz clic en el micrófono y habla: el texto aparece en la caja mientras hablas, transcrito en tu
propia computadora, así que el audio nunca sale de ella. El modelo de voz (670 MB) se descarga la
primera vez.

### Configuración con búsqueda

**Ctrl+,** abre la configuración, y basta con escribir: la opción aparece ahí mismo, de cualquiera de las
catorce partes, lista para cambiar. Los atajos, el sonido y el horario de silencio, el ancho de la
conversación, las teclas de enviar y de detener, el editor y la terminal que abren tus archivos.
**Restablecer** devuelve una parte entera a sus valores de fábrica, con **Deshacer**, y tus opciones se
pueden copiar a otra computadora.

![La configuración: el campo de búsqueda y las catorce partes a la izquierda y, a la derecha, las opciones de la conversación, del ancho del texto a la tecla que envía el mensaje](docs/imagens/configuracoes.png)

### Y además

- **Nada se pierde si algo se cae.** Si Vitral se cierra o la computadora se apaga, lo que se estaba
  ejecutando queda en pausa con **Reanudar**. Con un agente trabajando, la computadora no se suspende.
- **Siguiente mensaje sugerido.** Después de cada respuesta, la caja sugiere qué enviar; Tab lo
  acepta.
- **Tablero de ideas** (Ctrl+I) para lo que harás después.
- **Memoria del equipo.** Conecta un servidor de memoria compartida y los agentes comparten lo que
  aprenden; tú lo buscas y lo lees dentro de Vitral.

### Una conversación nueva en cualquier carpeta

![La paleta de conversación nueva: las carpetas que ya tienen conversaciones, con la ruta debajo de cada nombre, otra carpeta y sin carpeta](docs/imagens/novo-chat-em-outra-pasta.png)

### Encontrar lo que se dijo

Ctrl+F busca dentro de la conversación, con un contador, F3 para moverse entre coincidencias y las
coincidencias resaltadas, sin importar acentos ni mayúsculas.

![La búsqueda dentro de la conversación: el campo con el término, el contador de coincidencias y las coincidencias resaltadas a lo largo de la conversación](docs/imagens/busca-na-conversa.png)

## Instalar

### Lo que necesitas antes

- **Al menos un agente** instalado y con la sesión iniciada (cualquiera de los de arriba). Vitral
  ofrece instalarte Codex y Gemini.
- **Git.**
- Un **plan** que aguante varios agentes a la vez. Vitral muestra el uso de cada plan.
- Lo que falte aparece como un aviso en la ventana.

### Linux (x86_64)

```sh
curl -fsSL https://github.com/VictorMenegate/vitral/releases/latest/download/instalar.sh | sh
```

Sin `sudo` y sin compilar. El script comprueba `SHA256SUMS` (y la firma, si `minisign` está
instalado), descarga el paquete, prueba que el binario arranca e instala solo en tu carpeta
personal:

- la app en `~/.local/share/vitral/app/<versión>/`, con los enlaces `atual` (actual) y `anterior`;
- el acceso directo, los íconos y el comando `vitral` en `~/.local/bin` (si esa carpeta existe);
- los datos en `~/.local/share/vitral` y las preferencias en `~/.config/vitral`.

Necesita glibc 2.39 o más nueva (Ubuntu 24.04, Fedora 40 y posteriores).

**Las actualizaciones son automáticas.** Vitral busca la versión nueva, comprueba su firma, la
instala en segundo plano y te avisa una vez: "Versión X lista · Reiniciar". **Nunca se reinicia
solo**, y pregunta antes si hay agentes trabajando. En **Configuración › Actualizaciones** eliges
Automáticas, Solo avisar o Desactivadas. Si una versión nueva no abre dos veces, el siguiente intento
vuelve a la anterior y te avisa.

### Windows 10 (1809) y 11, x64

Descarga `vitral-<versión>-windows-x86_64-instalador.exe` de la
[última versión](https://github.com/VictorMenegate/vitral/releases/latest) y ejecútalo. La
instalación es por usuario, **sin administrador**.

- **SmartScreen avisa la primera vez.** El instalador no tiene un certificado de firma de código
  pagado, así que Windows muestra SmartScreen: **Más información › Ejecutar de todas formas**. La
  comprobación real es el SHA-256 y la firma minisign, abajo.
- La app va a `%LOCALAPPDATA%\Programs\Vitral`, con un acceso en el menú Inicio; los datos en
  `%LOCALAPPDATA%\vitral` y la configuración en `%APPDATA%\vitral`. Desinstalar quita solo el
  programa: los datos y la configuración se quedan.
- También necesitas **Git for Windows**: Claude Code ejecuta sus comandos en su Git Bash.
- También hay un `.zip` **portátil**: ejecuta `vitral.exe` directamente. Solo avisa de las versiones
  nuevas, con **Descargar**, que abre la página de la versión.

### Android 8 o más nuevo

En el móvil, abre
[`vitral-android.apk`](https://github.com/VictorMenegate/vitral/releases/latest/download/vitral-android.apk)
e instálalo. Android pide una vez que permitas instalar desde el navegador. Después, en la
computadora, abre **Configuración › Móvil**, actívalo y lee el código de **Mostrar código** con la app.

- El móvil y la computadora deben tener la misma versión. Cuando la de la computadora es más nueva, la
  app ofrece el APK correcto.
- Quien se conecta puede hacer lo mismo que tú en la app. ¿Perdiste el móvil? **Quitar**, en el mismo
  lugar.

## Comprobar lo que descargaste

Cada archivo de la versión está en `SHA256SUMS`, firmado con **minisign** (Ed25519). La clave pública
es [`pacote/vitral.pub`](pacote/vitral.pub), la misma que va dentro de la app para comprobar cada
actualización automática.

```sh
# en la carpeta donde descargaste los archivos de la versión
minisign -Vm SHA256SUMS -P RWTYL8CpwbDBQDlQSSec/5qzypGrJ8CnO/aKN6XDMIuKEQajo8ZmyHoS
sha256sum -c SHA256SUMS --ignore-missing
```

`vitral-versao.json` (el manifiesto que lee el actualizador) tiene su propia firma,
`vitral-versao.json.minisig`.

## Cómo funciona

```
tú
 │
 ├─ conversación "Cupón en el carrito" ─── directamente en ~/Proyectos/tienda
 ├─ conversación "Pie de página nuevo" ─── directamente en ~/Proyectos/sitio
 ├─ bot          "Revisor"             ─── en ~/Proyectos/tienda, llamado por las conversaciones
 └─ ...
```

- **Una conversación, una carpeta.** Cada conversación ejecuta su agente directamente en su carpeta:
  lo que cambia ya está en tu carpeta. El modo de permisos, el modelo, el esfuerzo y la cuenta se
  eligen por conversación.
- **Conversaciones que hablan entre sí.** El agente de una conversación le manda un mensaje a otra,
  abre una nueva o le pide algo a un bot. Después de 6 mensajes automáticos seguidos entre las mismas
  dos, Vitral te espera.
- **Tus datos se quedan contigo.** Las conversaciones viven en tu computadora, guardadas de una forma
  que resiste un corte de luz. El agente llama a su propio modelo con su propia sesión; la voz se
  transcribe localmente.

## Preguntas

**¿Hay una app de escritorio para Claude Code, Codex y los demás agentes que programan?**
Sí: Vitral los ejecuta en una ventana, varios a la vez, cada uno con su propia sesión.

**¿Puedo ejecutar varios agentes de IA en paralelo en el mismo proyecto?**
Sí. Cada conversación trabaja en su carpeta, y Vitral te avisa cuando dos editan el mismo archivo.

**¿Necesita una clave de API?**
No. Usa la sesión y el plan de cada agente que ya tienes.

**¿Mi código o mi voz van a algún lugar nuevo?**
No. El código va solo a donde tu agente ya lo envía, y la voz se transcribe en tu computadora. Si
activas la app del móvil, las conversaciones también van a tu móvil, cifradas de extremo a extremo.

## Lo que Vitral no es

- **No es un editor.** Vitral organiza y supervisa a los agentes; ellos escriben el código.
- **No es un modelo.** No tiene IA propia: usa los planes de tus agentes, y varios a la vez
  gastan más de ellos.
- **No es un servidor.** No hay servicio en segundo plano: cerrar la ventana deja en pausa lo que
  trabajaba, con **Reanudar** en la siguiente apertura (en **Hasta terminar**, la conversación sigue
  sola), y los flujos con horario corren mientras Vitral está abierto. Con el móvil activado, o con
  **Seguir con la ventana cerrada** en la configuración, sigue sin la ventana hasta que eliges
  **Salir**.
- **Uno por usuario.** Abrirlo de nuevo le pasa el pedido a la ventana que ya está abierta.

## Compilar desde el código

```sh
git clone https://github.com/VictorMenegate/vitral.git
cd vitral
cargo build                     # rust-toolchain.toml fija la versión de Rust
cargo test
./target/debug/vitral           # abre la app
./target/debug/vitral --versao  # versión, canal y commit, sin ventana
```

En Fedora, las dependencias de compilación: `libxkbcommon-devel libxkbcommon-x11-devel
wayland-devel vulkan-loader-devel fontconfig-devel freetype-devel libxcb-devel`. En Ubuntu 24.04:
`pkg-config libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev libx11-dev
libwayland-dev libvulkan-dev libfontconfig-dev libfreetype-dev`.

`CLAUDE_FALSO=1` cambia el agente por uno falso, que no llama a ningún modelo, para probar, y
`ferramentas/aceite-do-time.sh <binario>` ejecuta la prueba de punta a punta de los bots, los
canales, los flujos y el navegador. `ferramentas/prints-readme.sh <binario>` vuelve a tomar las
imágenes de este README, de la app real con datos de demostración.

## Más documentación

- **[Manual](docs/MANUAL.en.md)** (en inglés; el original en portugués es [LEIA-ME.md](LEIA-ME.md)):
  cómo funciona cada parte, lo que se decidió y las trampas.
- **[NOVIDADES.md](NOVIDADES.md)**: qué cambió en cada versión (en portugués); las notas de cada
  versión en GitHub tienen el mismo texto.

## Licencia

Vitral es MIT: mira la [LICENSE](LICENSE). El código y las fuentes de terceros que van incluidos
mantienen sus propias licencias, junto a ellos en el repositorio (`vendor/`, `assets/fontes/OFL.txt`).
