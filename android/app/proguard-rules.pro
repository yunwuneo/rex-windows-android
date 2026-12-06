-keep class com.sun.jna.** { *; }
-keep class uniffi.** { *; }
-keep class is.xyz.mpv.** { *; }
-keep class com.hierynomus.** { *; }
-keep class org.bouncycastle.** { *; }
-keep class kotlinx.serialization.** { *; }

# Desktop-only code in JNA, optional MBassador filters, and SMB Kerberos.
# Android uses JNA's native FFI and SMBJ's explicit NTLM authenticator.
-dontwarn java.awt.**
-dontwarn javax.el.**
-dontwarn org.ietf.jgss.**
