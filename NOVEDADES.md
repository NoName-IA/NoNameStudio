# Novedades de NoName Studio

Cada versión empieza con `## <número>`. La app muestra la sección de su versión la primera vez que
se abre ya actualizada (ventana «Novedades») y también en el aviso de actualización.

Para sacar una versión: subir el número en `Cargo.toml`, escribir su sección aquí, armar el .exe y el
APK en `dist/` (`tools\armar.ps1`) y hacer commit + push a main. Las apps instaladas la detectan solas.

## 1.3.19

### Grabar con la canción sonando
- «Grabar MIDI» ahora también graba con la canción (Playlist) sonando, no solo con el patrón en bucle. Lo que tocas va al clip del patrón que está bajo el cabezal; si ahí no hay ninguno, se pone uno solo en la primera pista libre.
- Vale para el Piano Roll, el teclado de la PC, un teclado MIDI y las teclas inteligentes.

### Laboratorio de sonido
- Nuevo botón «Grabar»: dale Play, toca el teclado del Laboratorio (o el de la PC) y las notas quedan escritas en el patrón, o en la playlist si suena la canción.

## 1.3.18

### Laboratorio de sonido (F6)
- Arma tu propio instrumento uniendo módulos con cables: osciladores, LFO, envolventes, filtros, amplificador, mezclador, distorsión, eco, teclado y salida.
- Arrastra desde una salida (derecha de cada módulo) hasta una entrada (izquierda) para conectar. Toca una entrada conectada para levantar el cable. La × o la tecla Supr quitan el módulo elegido.
- Perillas: arrastra para ajustar, doble clic para volver al valor de fábrica.
- 8 sonidos listos para empezar: Inicial, Bajo ácido, Pad que respira, Campana FM, Lead con vibrato, Pluck, Bombo sintético y Viento.
- Tócalo con el teclado de abajo o con el de la PC (Z a M y Q a U; las flechas cambian de octava). Arriba a la derecha ves cómo suena.
- Es un instrumento más del proyecto: «Abrir en el Piano Roll» para escribirle notas, y en el Channel Rack su botón «Laboratorio» te trae de vuelta. «Ordenar» acomoda los módulos del sonido a la salida.

### Video para redes (F7)
- Convierte tu canción en un video MP4 listo para historias, Reels, TikTok o YouTube.
- Elige la canción (la del proyecto o cualquier audio), una portada, título y artista.
- Elige qué parte va en el video: entera, 15, 30 o 60 s, o «A tu gusto»: en la barra con la forma de la canción arrastra el inicio y el fin, mueve el tramo entero, o escribe los tiempos (por ejemplo 1:05). «Ir a la parte más fuerte» lo lleva al coro.
- 4 estilos que se mueven con la música: Portada, Círculo, Onda y Vinilo; 6 paletas de color; formato vertical, cuadrado u horizontal; puntitos de luz y fondo con la portada difuminada.
- Mira cómo queda en vivo y escúchalo antes de crearlo. Si la canción viene del Piano Roll con letra, sale como karaoke.
- Se guarda en tu carpeta de exportación (en el teléfono, en Películas › NoName Studio) y se puede compartir directo.

### MixEngine
- Buscador nuevo en la lista de canciones, bien a la vista, con lupa y × para borrar. Busca por título o artista (con o sin tildes) en la carpeta y en sus subcarpetas. Ctrl+F lo abre y Esc lo borra.
- Sin carpeta elegida, la lista del medio queda vacía hasta que elijas una a la izquierda.
- Las filas ya no tienen los botones «A B +»: arrastra la canción a un plato o a la cola, haz doble clic para cargarla en el plato que no suena, o usa el clic derecho (en el teléfono, tócala). Las que están en la cola llevan su número.
- AutoMix: un botón pasa a la cola todas las canciones que se ven en la lista (la carpeta entera o lo que encontraste) y, si ya están, las quita. También hay «Vaciar».
- La transición se mudó al mezclador, justo debajo del crossfader (que es lo que mueve). Muestra de qué plato a cuál va (A → B), el tipo y cuánto dura, y se llena mientras mezcla. La flechita de al lado elige el tipo.
- Audífonos: un toque divide la salida (parlantes por la izquierda, audífonos por la derecha), manda a los audífonos la próxima canción y abre un panel con el dibujo del cable en Y. Ahí mismo eliges qué plato escuchas, la mezcla con el master y el volumen.

## 1.3.17

### MixEngine y el estudio, más unidos
- Si pusiste tu canción del estudio en un plato y después la cambias, el plato lo avisa: «Cambió en el estudio · actualizar». Tócalo y se prepara otra vez, sigue desde donde iba, a la misma velocidad, con sus cues y sonando si estaba sonando.
- Al llevar una canción entera de un plato a la Playlist, su primer golpe cae justo al empezar un compás, así queda en la cuadrícula de tu proyecto (antes podía quedar corrida).

### Carpetas
- Nuevo lugar «Mis exportaciones» en la lista de carpetas, en el estudio y en MixEngine: ahí están tus canciones exportadas y las mezclas grabadas, aunque cambies la carpeta en Ajustes.
- Si una carpeta sale dos veces (por ejemplo, si exportas al Escritorio) ahora aparece una sola vez, con los dos nombres.

### BPM y tono que no se olvidan
- MixEngine recuerda el BPM, el tono y la duración de cada canción, también al cerrar la app.
- Al abrir una carpeta, las canciones que todavía no conoce se analizan solas en segundo plano (arriba de la lista ves «Analizando 3/40»). Las columnas BPM y Tono se van llenando sin tener que cargar cada canción en un plato.
- Si cambias un archivo de música, se vuelve a analizar.

### Por dentro
- El código quedó ordenado en dos partes: el núcleo (lo que suena, guarda y analiza) y la interfaz (lo que ves). El README explica todo.

## 1.3.16

### Transición nueva
- Arriba queda solo el botón «Transición» y, al lado, una bolita: tócala para ver todos los tipos de transición y cuánto dura (1, 2, 4 u 8 compases).
- Once tipos: Suave, Filtro, Eco, Ping-pong, Reverb, Barrido, Tartamudeo, Cortes, Subida, Freno y Corte. Pasa el ratón sobre cada uno para ver cómo suena.
- Todas van al compás: la canción nueva entra al empezar un compás y queda en el mismo lugar del compás que la que sale (no solo en el mismo tiempo), y los cambios (graves, efectos, el final) caen siempre al empezar un compás.
- Mientras mezcla, la fila de efectos del plato que sale muestra la página con el efecto que se está usando, para que lo veas moverse.

### Efectos al ritmo
- Eco y Ping-pong siguen la velocidad del plato: si subes o bajas el tempo, las repeticiones siguen cayendo en el tiempo (antes se corrían).
- Filtro, Flanger, Phaser y Wah se mueven con los tiempos de la canción, no con un reloj aparte: empiezan siempre en el compás y dos platos en sync se mueven juntos.

### Clics más firmes
- Los pads de Cues, Bucles y Partes responden al apretar, como los de Scratch y Sampler. Antes respondían al soltar y, si los mantenías un rato o corrías un poco el dedo, no hacían nada.
- Play / pausa responde al apretar, para que la canción entre justo en el golpe.
- El giradiscos agarra el disco apenas lo tocas (en modo vinilo se queda quieto bajo la mano); antes había que moverlo unos píxeles para que respondiera.

## 1.3.15

### MixEngine más cómodo
- La lista de canciones de abajo ahora ocupa casi la mitad de la pantalla, para ver muchas más canciones a la vez.
- Íconos nuevos en la lista: las carpetas llevan su carpetita y cada canción un disquito con la etiqueta del color de su formato (mp3, wav, flac, m4a, ogg). Si la canción está en un plato, el aro toma el color de ese plato y gira mientras suena.
- Arrastra una canción de la lista a un plato (o a su onda de arriba) para cargarla ahí, o a la cola de AutoMix para sumarla al final. Lo que tienes debajo se ilumina mientras la llevas.
- El volumen de cada plato arranca en 50 %, que es la canción tal como viene. De ahí lo puedes subir hasta 100 % (el doble).
- Al poner el ratón en la mezcla (ondas, giradiscos, perillas, deslizadores y crossfader) el cursor es una mano, no la cruz de mover.
- El giradiscos ahora es un vinilo: surcos finos, brillo de luz y la etiqueta del color del plato girando en el centro.
- Botón chiquito «0» debajo de la velocidad: la devuelve a la normal poco a poco. La velocidad arranca con rango de ±16 % y ahora llega a ±25 % y ±100 %.

### Pads
- Todo el plato y el mezclador entran enteros en la pantalla, sin barras para desplazarse: las perillas, los volúmenes y los pads se acomodan al alto que haya.
- Pads nuevos de goma, con los grises de NoName Studio: cada uno tiene una línea de luz tenue del color del plato, su número en la esquina y, al encenderse, se llena de rojo (A) o cian (B) y brilla alrededor. Al apretarlo se hunde un poco.
- La columna de grupos marca el elegido con una barra del color del plato del lado de los pads.
- Fila del bucle nueva, en grupos de botones pegados que llenan todo el ancho: largo del bucle (‹ 4 ›), Entrada y Salida, y el salto (« 4 »). Con un bucle puesto, el largo se enciende y una rayita muestra por dónde va dentro del bucle.
- Ocho grupos en una columna en el borde de afuera de cada plato: Cues, Bucles, Rolls, Slicer, Cuadrícula, Scratch, Sampler y Partes. Tocas uno y los 8 pads cambian a ese grupo. El giradiscos y la velocidad quedan hacia adentro, junto al mezclador.
- Los saltos pasan a la fila del bucle: los botones « y » saltan para atrás o para adelante los tiempos del medio (de ½ a 16; clic en el número para cambiarlo).
- Rolls (tartamudeo): mientras mantienes el pad se repite un trozo cortito de la canción, de 1/32 a 4 tiempos, empezando justo en el trozo donde va; al soltarlo, la canción sigue donde habría ido. Ya no cambian el largo del bucle.
- Cuadrícula: 4 pautas que parten cada compás en trozos de 1/4 de tiempo y los reordenan al ritmo, para que la canción se remezcle sola. Tocar la misma pauta otra vez la apaga y la canción vuelve a sonar normal, sin haber perdido su lugar.
- Scratch: 16 scratches en dos páginas (Baby, Flares, Backspin, Cuts, Disco, Chirp Flare y más). El plato los hace solo al ritmo de la canción, abriendo y cerrando el crossfader, y al terminar sigue donde habría ido.
- Sampler: 8 pads con sonidos para tirar encima de la mezcla (bocina, sirena, láser, impacto, bombo, aplauso, platillo y subida). Tocarlo otra vez lo calla, y si arrastras una canción de la lista a un pad, ese pad pasa a tener esa canción.

### Plato
- Botón «···» en la cabeza de cada plato con: Clonar el otro plato (la misma canción, en el mismo lugar y a la misma velocidad), Tono igual al otro plato (sube o baja los semitonos para que las dos canciones combinen), Tono original, Repetir canción al terminar, Deshacer carga (vuelve la canción que había, donde iba) y Expulsar canción.
- Cuando una canción termina, darle play la vuelve a empezar desde el principio.
- En los últimos 30 segundos, el tiempo que le queda a la canción parpadea en rojo.
- Nuevo grupo de pads Slicer: los 8 tiempos donde va la canción quedan en los 8 pads; mantén uno para repetir ese tiempo y al soltarlo la canción sigue donde habría ido.
- En la lista, las canciones que ya sonaron en la sesión salen más apagadas y dicen «ya sonó».

- Clic derecho en un pad de Cues lo borra sin saltar ni hacer sonar nada. Los pads solo se aprietan con el botón izquierdo.
- Botón cuadrado ■ al lado de CUE: para la canción y la deja al principio.
- CUE arreglado: si la canción suena, vuelve al cue y se queda quieta (antes a veces movía el cue a donde iba la canción). Quieta, marca el cue donde estás y suena mientras lo mantienes; al soltar vuelve al cue.
- Debajo del crossfader quedan solo dos botones: «Curva» (Suave para mezclar, Corte para scratch; un clic cambia) y «Audífonos», un menú con la explicación, «Dividir salida» y qué plato va a los audífonos.

### Carpetas
- Escucha previa: en la lista de canciones, toca el disquito de una canción para oír cómo suena desde el principio (el disco gira y un aro muestra cuánto va). Otro toque la calla y la vuelve al principio. No pasa por el crossfader ni queda en la grabación; con «Dividir salida» suena solo en los audífonos.
- Si sueltas o cargas una canción en un plato que está sonando, sale un aviso «¿Sustituirla?» con Sí y No (Enter / Esc). El plato sigue sonando hasta que elijas.
- Las carpetas que eliges con «Otra carpeta…» quedan guardadas en la lista de la izquierda; con clic derecho se quitan de la lista (no se borra nada).
- Íconos de carpeta en gris, como el resto de NoName Studio.

### Transición automática
- Botón «Transición» arriba (o la tecla T): con una canción sonando y otra cargada en el otro plato, la app hace el cambio como un DJ. Pone la nueva al mismo tempo, la hace entrar justo al empezar un compás y mueve sola el crossfader, los graves, el filtro y el eco. Mientras tanto ves moverse las perillas. Otro toque la cancela y deja todo como estaba.
- Arriba, en la caja «Transición», eliges el estilo (Suave, con cambio de graves a la mitad; Filtro; Eco; Corte) y cuántos compases dura (1, 2, 4 u 8), y el botón «Mezclar» se va llenando mientras mezcla.
- Al terminar la transición (o un cruce de AutoMix), la velocidad de la canción nueva vuelve despacio a la normal; antes se quedaba más rápida o más lenta.
- Si mueves el crossfader a mano durante la transición, mandas tú: se cancela y todo queda como estaba. Si a la canción que sale le queda poco, la transición se acorta para terminar antes del final. AutoMix espera a que termine la transición.

### Arriba en MixEngine
- La barra de arriba queda más limpia: sin el botón AutoMix (está abajo, junto a la cola) y sin «Volver al estudio» (para eso están las pestañas y F5).
- «Grabar mezcla» nuevo: una cápsula con el punto rojo; mientras graba, el punto late, dice REC y corre el tiempo.
- Los botones del pulgar del ratón (atrás y adelante) ahora pasan también por MixEngine, igual que por las demás vistas.

### Más efectos
- Cuatro efectos nuevos en cada plato: Phaser (remolino que gira cada 8 tiempos), Ping-pong (eco que salta de izquierda a derecha), Wah (el sonido «habla» en cada tiempo) y Ruido (barrido de ruido que sube en 8 tiempos, para las subidas antes de un drop).
- La fila de efectos tiene dos páginas: la flechita del final cambia de página y muestra un punto si hay efectos prendidos en la otra.

### MixEngine y tu canción
- Botón «Tu canción» arriba (y «Cargar tu canción del estudio» en el menú «···» del plato): pone la canción de tu Playlist en un plato, tal como saldría al exportarla, para compararla con una canción de referencia (volumen, graves, tempo) o ver si mezcla bien.
- «Llevar al estudio» en el menú «···» del plato: manda la canción, o solo el bucle que tengas puesto, a una pista nueva de la Playlist ya ajustada a tu tempo, o a un NN Sampler nuevo para tocarlo con los pads. Si separaste la canción en partes, también puedes llevar solo la voz, la batería, el bajo o lo demás.
- La mezcla que grabas cae sola en una pista nueva de la Playlist (Ctrl+Z la quita), además del WAV.

### Efectos y teclas
- Dos efectos nuevos por plato: Filtro (abre y cierra cada 4 tiempos) y Cortar (corta el sonido al ritmo, a 1/2, 1/4 o 1/8 de tiempo).
- Espacio pone play o pausa al plato que tiene el ratón encima, en cualquier parte de ese plato o de su onda.
- Con el ratón sobre un plato, las teclas 1 a 8 son sus cues: si el cue está vacío lo marcan y si ya está, saltan ahí.
- Con AutoMix encendido ya puedes pausar: queda quieto hasta que le vuelvas a dar play.
- Un plato pausado solo vuelve a sonar con el botón de play o con Espacio encima de ese plato: Espacio fuera de los platos no hace nada, y los cues, el bucle y el slicer ya no lo arrancan solos (solo lo llevan a ese lugar). Si lo paras con CUE, AutoMix tampoco lo vuelve a arrancar.

## 1.3.14

### MixEngine con cara nueva
- Diseño más limpio: barra fina arriba con reloj, vúmetro del master, AutoMix, Grabar y volumen general.
- El plato A va en rojo eléctrico y el B en cian eléctrico: ondas, giradiscos, botones encendidos, pads y crossfader.
- Cada plato: título y artista a la izquierda, tiempo que queda y BPM grande a la derecha, la canción entera en una franja (salta con un toque y parpadea en los últimos 30 segundos).
- La velocidad va en el borde de afuera, el giradiscos grande con CUE · PLAY · SYNC debajo, y hacia el centro el bucle, los efectos, los interruptores y los pads.
- El mezclador del medio pone las perillas de A y B frente a frente, con los volúmenes y sus vúmetros juntos.
- Abajo, el navegador: carpetas a la izquierda, canciones en columnas (título, artista, BPM, tono, duración) con botones A, B y + en cada fila, y la cola de AutoMix a la derecha. Doble clic en una canción la carga en el plato que no está sonando.

## 1.3.13

### MixEngine (F5)
- Un espacio nuevo para mezclar canciones en vivo, como DJ: entra con F5 o con la pestaña «MixEngine» de arriba (en el teléfono, la última pestaña). F5 otra vez o «Volver al estudio» te regresa.
- Dos platos, A y B, con las ondas de las dos canciones corriendo arriba, una sobre otra, con la rejilla de tiempos, los cues y el bucle marcados. Arrastra la onda para moverte o hacer scratch; Ctrl + rueda la acerca o la aleja.
- Al cargar una canción se calcula sola su velocidad (BPM), su tonalidad (con la notación de rueda, por ejemplo 8A) y dónde cae el primer golpe.
- Cada plato tiene giradiscos (scratch con «Vinilo», o empujar el tempo sin él), CUE, Play, SYNC (toma el tempo del otro plato y cae en el mismo lugar del compás), velocidad de ±8, ±16 o ±50 %, «Tono fijo», cambio de tono en semitonos, Slip, Reversa y Freno.
- Pads con cuatro modos: Cues (8 por canción), Bucles (de 1/4 a 32 tiempos), Saltos (de medio tiempo a 16) y Partes: separa la canción en voz, batería, bajo y lo demás, y prende o apaga cada una («Solo voz», «Sin voz», «Solo ritmo»…).
- Bucles a mano (Entrada / Salida), mitad y doble, y efectos por plato: Eco, Flanger, Reverb y Crusher, cada uno con su cantidad.
- Mezclador: ganancia, ecualizador de 3 bandas con corte, filtro de una perilla, volumen con vúmetro, pre-escucha por audífonos, crossfader con curva suave o de corte y «Dividir salida» (con un cable en Y, el master por un lado y los audífonos por el otro).
- Abajo, las canciones de tus carpetas con buscador: «A» o «B» para cargar, doble clic al plato libre, «+ Cola» para AutoMix.
- AutoMix: con la cola llena mezcla solo; cuando a la canción le quedan unos segundos entra la siguiente en sync y el crossfader pasa despacio. El largo del cruce se elige en la pestaña de la cola.
- «Grabar mezcla» guarda lo que sale del master en un WAV en tu carpeta de exportar.
- Teclas: Q, W y E (Play, Cue y Sync del plato A); I, O y P (los del B); flechas izquierda y derecha para el crossfader.

### Teclas de las ventanas
- Channel Rack, Piano Roll, Mixer y Pads ahora van con F1, F2, F3 y F4. F5 abre MixEngine.
- Renombrar la pista elegida pasa a Shift+F2. Todas se pueden cambiar en Ajustes > Teclas.

### Moverte por la canción
- Botón «Seguir» arriba en la Playlist y en el Piano Roll: puesto (como siempre), la vista corre con el cabezal mientras suena; quitado, la vista se queda donde la dejes y te mueves libre.
- Con «Seguir» puesto, la rueda del mouse también te deja mirar otra parte mientras suena: la vista espera un momento y después vuelve al cabezal (antes solo lo hacía al arrastrar).

### Cortar
- Botón «Cortar» en la Playlist: una tijera que corta un clip de audio o de automatización justo donde lo tocas (con el imán o la rejilla). Una línea muestra dónde va a quedar el corte. Mientras está puesta los clips no se arrastran, pero la vista se sigue moviendo con la rueda.

## 1.3.12

### Imán
- La rejilla de la playlist tiene «Imán» (viene puesto): mueves clips, bordes, el cabezal y el bucle libres, y cuando pasan cerca de un compás, un tiempo, el borde de otro clip, el cabezal o el bucle se pegan solos. «Compás», «Tiempo» y «1/16» siguen ahí si quieres todo en cuadrícula.
- El bucle ya no va solo por compases: puede empezar y terminar en cualquier punto.

### Grabar
- Al terminar de grabar, el cabezal vuelve a donde empezaste. Si borras esa toma, también vuelve ahí, listo para grabar de nuevo.

### Exportar
- «Descargar stems»: un WAV por cada pista de la playlist (con sus efectos), en una carpeta.
- Al exportar en cualquier formato, el botón Exportar se llena con el avance, un anillito gira y muestra el porcentaje; al terminar aparece un visto con «¡Listo!». Mientras exporta, clic en el botón para cancelar.

## 1.3.11

### Grabar
- Al grabar, la canción arranca 4 segundos antes del cabezal para que entres a tiempo; la toma empieza justo en el cabezal. Se cambia en el menú del metrónomo: «Empezar antes de grabar» (No, 2 s, 4 s u 8 s). Con esto ya no suena la precuenta.
- La toma va a la pista que tengas elegida en la playlist (clic en su cabecera o en su carril).

### Playlist
- Al pasar por el borde de un clip el cursor cambia: arrastra el borde para acortarlo o alargarlo. El audio se alarga solo hasta donde termina su archivo.
- Agarra la flechita de la esquina de arriba a la derecha de un clip de audio y arrástrala: el sonido se repite hacia la derecha (la última vuelta puede quedar cortada).
- Clic derecho en un clip: «Bucle en este clip».
- Clic derecho en un lugar vacío de una pista: pegar, importar audio aquí, grabar aquí, poner el patrón y el tamaño de la cuadrícula.
- Clic derecho en una pista: copiar, cortar y pegar la pista, elegir su color, grabar en esta pista, importar audio aquí y exportar la pista como audio (WAV).

## 1.3.10

### Reloj de la canción
- El visor de arriba ahora dice los minutos y segundos que van sonando (02:15.4).
- Tócalo para elegir entre «Minutos y segundos» y «Compases y tiempos» (el modo de antes). La app recuerda tu elección.

## 1.3.9

### Separar y recrear una canción
- La ventana ahora va por pasos: 1) elige la canción, 2) en cuántas pistas, 3) la calidad y 4) lo que quieras además. Cada opción es una tarjeta que se elige con un toque y dice para qué sirve.
- Cada calidad muestra cuánto tarda con tu canción («unos 6 min», «al instante»), y debajo del botón «Separar» se resume lo que va a pasar.
- La letra siempre adivina el idioma sola: ya no hay que elegirlo.

## 1.3.8

### Acerca de
- «Acerca de NoName Studio» más limpio: sin la lista de tecnologías ni el enlace al repositorio, y con «Hecho por y para amantes de la música».

## 1.3.7

### Exportar
- El proyecto con todo su audio ahora está donde se exporta la canción: botón «Exportar» › «Proyecto completo (.nns)». Es una sola opción (ya no está en el menú Archivo): se abre con doble clic, en la PC o en el teléfono, y suena igual.

## 1.3.6

### Proyectos
- «Compartir proyecto (con audio)…» en el menú Archivo: guarda un .nns que lleva adentro todo su audio (pistas separadas, samples y grabaciones). Mándalo por WhatsApp u otro medio y ábrelo en el teléfono u otra PC: el audio se pone en su lugar y suena igual. El guardado normal sigue siendo liviano, sin el audio.
- El audio va comprimido sin pérdida: pesa menos de la mitad (una canción separada en 4 pistas pasa de 175 MB a 76 MB) y al abrirlo queda idéntico al original. Se prepara y se abre en segundo plano, sin congelar la app.
- Si a un proyecto le falta un audio, ya no se queda en «cargando…» para siempre: el clip dice «falta el audio» y al abrirlo te avisa cuántos faltan y qué hacer.

### Teléfono
- La ventana de Novedades (y los demás cuadros) sale centrada al actualizar, como en la PC; antes quedaba arriba a la izquierda.

## 1.3.5

### Piano
- Casilla «Sonidos de piano» en la barra del piano. Apagada (como viene), el piano suena con el instrumento de la pista: lo que tocas es lo que se va a escuchar. Prendida, suena con el piano que elijas al lado.
- Si grabas MIDI con la casilla prendida, la pista pasa sola a sonar con ese piano (con la sala, si es el Gran concierto), así lo grabado suena igual que lo que tocaste. Se deshace con Ctrl+Z.
- Shift + Espacio prende y apaga «Mantener» mientras tocas en el Piano Roll (en el resto de la app sigue siendo «Detener»). Se puede cambiar en Ajustes › Atajos.

### NN Wave
- Ventana ordenada: los presets van en una lista desplegable (antes una fila larga que se salía de la pantalla), las cajas van en dos filas del mismo alto, las perillas ya no se pisan y tienen nombres claros (Ataque, Caída, Sost., Final; «Fuerza» en el filtro).

## 1.3.4

### Piano
- «Gran concierto» todavía más grande: suena mucho más fuerte y con una sala más larga, y un limitador suave evita que los acordes fuertes saturen.
- El piano arranca con «Piano de cola (clásico)» elegido.
- Al tocar el piano, las teclas se hunden y cambian de tono con una transición suave, en los grises de la app.

### Piano Roll
- «Grabar MIDI», «Teclado PC» (con su esquema de teclas), «Piano horizontal» y «Teclas inteligentes» ahora están arriba, en la barra del Piano Roll, siempre a mano. Ya no hay que bajar en el panel de la izquierda para encontrarlos.

## 1.3.3

### Piano
- «Gran concierto» suena imponente: el piano de cola en una sala de conciertos grande, ancho y con más volumen, como en un teatro lleno.
- Vuelve el piano de cola clásico, tal cual y sin sala: «Piano de cola (clásico)».
- «Mantener» deja sonar muchas más notas a la vez: ya no se cortan las primeras cuando tocas rápido con el pedal puesto.
- Al hacer clic en las teclas del piano de la izquierda, suenan con el sonido elegido en «Sonido».

## 1.3.2

### Piano
- Más sonidos en «Sonido» de la barra del piano: Vibráfono, Sitar, Caja de música y Kalimba. El piano de cola ahora se llama «Gran concierto» y el Rhodes, «Eléctrico».

## 1.3.1

### Piano
- «Sonido» en la barra del piano: tócalo con un piano de verdad aunque el canal tenga otro instrumento. Hay ocho, grabados de instrumentos reales: piano de cola, piano brillante, piano de bar, piano de cola eléctrico, Rhodes, piano eléctrico FM, clavecín y clavinet.
- Es solo una opción: por defecto suena el instrumento del canal, como siempre. El piano elegido solo cambia lo que escuchas al tocar; lo que grabas se escribe en el canal y suena con su instrumento.

## 1.3.0

### Plugins VST3
- Ahora se cargan plugins VST3 además de CLAP: instrumentos y efectos, con su ventana, sus parámetros (y automatización) y su estado guardado en el proyecto. Se buscan en Common Files\VST3 y en las carpetas de Ajustes. Si un plugin viene en los dos formatos, se usa el CLAP.

### Efectos nuevos
- Vocoder: voz de robot. Tu voz le da forma a un sintetizador que toca la nota que elijas, con 8 a 32 bandas, formante y aire.
- Reverb por convolución: salas simuladas (cuarto, estudio, placa, sala de conciertos, cueva y catedral) con tamaño, brillo y pre-retardo.
- Cortes al ritmo: corta, repite, frena o da vuelta el sonido al compás de la canción. Diez patrones: bombeo, puertas, tartamudeo, repetir, medio tiempo, frenada, reversa y acelerón.
- Granular: rompe el sonido en granitos y los vuelve a sembrar, con tamaño, densidad, dispersión y tono.
- Transientes: más o menos golpe al inicio de cada sonido y más o menos cola.

### Generador de progresiones
- Ventana nueva en las herramientas del Piano Roll: hasta 8 acordes de la escala (tríada, séptima, sus2, sus4 o add9), cada uno de ½ a 4 compases.
- «Tirar el dado» arma una progresión que suena bien; «Sacar del patrón» encuentra los acordes de lo que ya tocaste; y hay 14 progresiones conocidas.
- Nueve estilos para tocarla (bloque, golpes, arpegios, pop, balada, dembow, charleston), línea de bajo opcional y conducción de voces. Escúchala antes de escribirla en el patrón.

### Pads y sampler
- Capas en el NN Sampler: hasta 8 sonidos en el mismo pad, según la fuerza del golpe, todos juntos, en ronda (uno distinto cada golpe) o por zonas de teclas, para armar un instrumento con varias muestras.

### Piano Roll
- «Notas fantasma…»: eliges de qué canales se ven las notas de fondo.

## 1.2.12

### Piano
- Piano horizontal (opcional) debajo del Piano Roll; el vertical sigue siendo el principal. Se prende con «Piano horizontal» y se toca con el mouse o con el teclado. Cada tecla muestra su letra y se ilumina mientras suena.
- Arriba del piano: transposición en semitonos, «Mantener» (como el pedal: lo que sueltas sigue sonando), volumen del piano (hasta 200 %) y el instrumento que suena.
- Nuevo esquema de teclas «1 2 3… Q W E…», como los pianos virtuales: 1 … 0, Q … P, A … L y Z … M son 5 octavas de teclas blancas (de C2 a C7) y con Shift tocas la negra. El de antes, «A S D F…», sigue y se elige en «Teclas».
- En el teléfono, el teclado del Piano Roll también tiene transposición, «Mantener» y volumen.

## 1.2.11

### Piano Roll
- Tócalo con el teclado de la PC, el de escribir: la fila A S D F G H J K L Ñ son las teclas blancas y W E T Y U O P las negras. Z y X bajan y suben una octava; C y V, la fuerza. Cada tecla del piano muestra su letra y se ilumina mientras la tocas. Con «Grabar MIDI» y el patrón sonando, lo que tocas se escribe. Se prende o apaga con «Tocar con el teclado de la PC».

### Playlist
- «Cortar en el cabezal» (Ctrl+B): corta el clip o los clips elegidos justo donde está el cabezal. Sirve con clips de audio y de automatización.

## 1.2.10

### Letra de la canción
- Al separar con «Sacar la letra», la letra ya no se pierde si una pista no se puede guardar (por ejemplo, con el disco lleno) o si la IA se cierra a mitad: la voz que ya salió se usa igual y te avisa qué faltó.
- Ya no se cortan las últimas líneas de una letra larga.
- La letra entra con una animación: las líneas aparecen una tras otra, subiendo. Si el panel Letras está cerrado, el botón «Letras» brilla hasta que lo abras, y ahí se anima.

## 1.2.9

### Separar y recrear
- Cada pista separada aparece en la Playlist apenas está lista (la voz primero), sin esperar a que termine todo. Al final, si recreas la canción, se alinean solas al compás.
- La letra ya no se queda sin sacar si le das a «Separar» apenas abres la ventana.

### Reproducir
- Pausa de verdad: si pausas mientras suena, al darle play sigue desde ahí. El cuadrito (detener) para y vuelve al principio de la canción.

## 1.2.8

### Actualizaciones
- Al actualizar, tu trabajo se guarda y se vuelve a abrir solo en la versión nueva, tal como lo tenías. Si era un proyecto nuevo sin nombre, vuelve sin nombre y con sus cambios, para que lo guardes donde quieras.
- Si lo publicado todavía es la misma versión, la app ya no lo instala ni lo vuelve a bajar una y otra vez: avisa qué pasó.
- Una descarga que se queda colgada ya no deja la animación de «descargando» para siempre.

## 1.2.7

### Separador
- Nueva opción «Sacar la letra de tu canción»: al separar, la letra queda escrita en el panel de notas, en español, inglés u otro idioma.
- Junto a la opción eliges el idioma en que se canta, o «Adivinar»: escucha varias partes de la canción, así una voz con efectos al comienzo ya no hace que la letra salga en otro idioma.
- Cada palabra cae en el momento exacto en que se canta: después de escribir la letra, un segundo paso la acomoda letra por letra sobre la voz (español, inglés, portugués, francés, italiano y alemán).
- Ya no se saltan los coros y se quitan frases que no están en la canción («¡Gracias!», «Suscríbete…»); los números salen escritos con letras.
- «Volver a sacar solo la letra»: si la canción ya está separada, saca la letra de nuevo desde la pista «Voz», sin separar otra vez.

### Panel de notas
- Arriba eliges «Notas» para tus ideas o «Letra» para la letra de la canción; las dos se guardan en el proyecto.
- En «Letra», el interruptor «Karaoke» hace que la letra siga la canción: la línea que se canta se ilumina como en Spotify y el panel la va siguiendo solo. Apagado, la letra queda quieta para escribirla o corregirla, y lo que corrijas sigue sincronizado.
- Toca una línea del karaoke para saltar a esa parte de la canción.
- La primera vez se descarga lo necesario para sacar la letra, con su animación de descarga.

## 1.2.6

### Separador con IA
- Al bajar el motor de IA ya no dice solo «instalando»: una animación muestra qué se baja, el porcentaje, los MB y la velocidad, paso por paso.
- La primera vez que se usa un modelo de IA, también se ve su descarga con su porcentaje.
- Mientras se separa, una animación muestra la canción abriéndose en sus pistas (voz, batería, bajo…).
- Si la PC ya tiene el motor de una versión anterior, la versión nueva lo usa y no lo vuelve a bajar.

### Actualizaciones
- Al abrir una versión nueva, el acceso directo viejo del escritorio se borra y queda uno nuevo; los del menú Inicio y la barra de tareas abren la versión nueva.
- Si la versión anterior estaba instalada, la nueva toma su lugar.
- Se borran los instaladores y .exe viejos de NoName Studio que quedaron en Descargas y el escritorio.

## 1.2.5

### Separador con IA
- Arreglado «Getting requirements to build wheel: finished with status 'error'» en PCs que ya tenían otra versión de Python: la app ya no usa el Python de la PC, sino uno propio que baja de python.org (sin instalador, sin ventanas, sin permisos de administrador y sin tocar el Python que ya tengas).
- Si la instalación falla, el aviso muestra el error real en vez de «revisa tu conexión».

## 1.2.4

### Separador con IA
- Si la PC no tiene Python, ya no hace falta ir a python.org: el botón «Instalar Python y el separador con IA» baja el instalador oficial e instala todo solo, sin ventanas ni permisos de administrador.

## 1.2.3

### Tutorial
- Nuevo tutorial más corto: cada paso pasa solo al siguiente cuando haces la tarea, sin botón «Siguiente».
- Si empiezas con un proyecto vacío, arma una base de trap oscuro y marca dónde poner los golpes y las notas.
- Movimientos más suaves y el recuadro siempre señala el botón correcto.

### Animaciones
- El panel del Piano Roll cae y rebota al abrirlo o plegarlo.
- Los grupos de la Playlist se pliegan como acordeón y las ventanas aparecen con suavidad.

### Arreglos
- «Abrir carpeta» después de exportar abre la carpeta correcta; los stems también muestran el aviso.
- Los ajustes se guardan al cerrar su ventana.

## 1.2.2

### La app
- Nueva ventana «Acerca de NoName Studio»: toca el logo de arriba (o Archivo > Acerca de) para ver la versión, el creador, la licencia y los créditos.
- Licencia de uso gratuito: se puede descargar y usar gratis, y la música que hagas es tuya.
- Las canciones exportadas (WAV y MP3) llevan en sus datos que se hicieron con NoName Studio.

## 1.2.1

### Instrumentos
- «Recientes» en el explorador de instrumentos: los últimos 8 que agregaste, arriba de todo.

### Actualizaciones
- Animación mientras se baja una versión nueva: un anillo con el avance (abajo a la derecha y en la ventana de actualización).
- Al abrir la versión nueva aparece el aviso «NoName Studio se actualizó a la versión …».

## 1.2.0

### Instrumentos
- Nuevo explorador de instrumentos: «+ Instrumento» en el Channel Rack con buscador, categorías y vista previa al tocar.
- NN Banco: 128 instrumentos reales (pianos, guitarras, bajos, cuerdas, metales, sintes…) y una batería completa.

### Separar y recrear canciones (PC)
- Separa voz, batería, bajo y otros con IA, sin instalar nada aparte: el motor viene con la app.
- Tres motores: Máxima, Alta y Clásica.
- Recrea la canción en el proyecto con sus propios sonidos (batería y 808 afinado) y los instrumentos que más se parecen.

### Piano Roll y Playlist
- Piano Roll renovado: panel lateral, fuerza de cada nota, transponer, humanizar, llevar a la escala y partitura.
- Playlist más cómoda: elegir varios clips y pistas, copiar y pegar donde quieras, arrastre suave y regla fija.
- Compás a elección (3/4, 6/8…), Teclas inteligentes con acordes y Paleta de loops que combinan.

### Grabar y mezclar
- Quitar ruido del micrófono mientras grabas.
- Efectos nuevos: amplificadores de guitarra y bajo, pedales, de-esser, doblador de voz, reverbs y efectos de una perilla.
- Pistas de guitarra y bajo en vivo, grupos de pistas, congelar y grabación en varias pistas a la vez.

### La app
- Se actualiza sola desde Internet (Ajustes > General > Actualizaciones: Automática o Manual con campana de aviso).
- Las ventanas ya no tiemblan al cambiar de opción.
- Proyectos en archivos .nns que se abren con doble clic.
