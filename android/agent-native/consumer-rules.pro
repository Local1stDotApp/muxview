# JNA finds its classes and the generated bindings' by name and reflection,
# so R8 keeps them whole.
-dontwarn java.awt.**
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { public *; }
-keep class app.local1st.muxview.ffi.** { *; }
