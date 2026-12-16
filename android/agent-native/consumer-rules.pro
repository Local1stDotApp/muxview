# JNA finds its own classes and members by name and reflection, so R8 keeps it whole.
-dontwarn java.awt.**
-keep class com.sun.jna.** { *; }

# In the generated bindings it finds only a structure's fields, by the names in its @FieldOrder, the
# structure's constructor, and a callback's one method. Android's default rules keep the names of the
# native methods, which are libmuxview_ffi's symbols.
-if class * extends com.sun.jna.Structure
-keep class <1> { <fields>; <init>(); }
-if interface * extends com.sun.jna.Callback
-keep interface <1> { <methods>; }
