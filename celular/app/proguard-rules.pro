# A biblioteca nativa procura as funções pelo nome da classe e do método.
-keep class com.victormenegate.vitral.Nucleo { *; }
# O iroh lê o DNS do sistema por estas classes do Android, chamadas pelo JNI.
-dontwarn org.slf4j.**
