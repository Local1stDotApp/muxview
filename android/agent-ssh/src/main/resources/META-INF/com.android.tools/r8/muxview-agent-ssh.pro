# R8 rules for an Android app built on this library; the Android Gradle plugin
# reads them from the jar.
#
# sshj asks for its cryptography by name, and BouncyCastle loads the class that
# goes with the name from a string, so R8 sees no one use it. Kept are the
# classes behind what sshj's DefaultConfig can negotiate and its key files need,
# and no others: BouncyCastle whole would add 1.6 MB to the app. An app that
# asks BouncyCastle for something else keeps that itself. KeepRulesTest fails
# when sshj asks for a class missing here.

# sshj loads the provider by its name too.
-keep class org.bouncycastle.jce.provider.BouncyCastleProvider { <init>(); }

# A family's Mappings registers its algorithms under class names it builds from
# the family's own, MD5 and $Digest, so MD5 has to keep its name as well.

# Digests and their HMACs
-keep class org.bouncycastle.jcajce.provider.digest.MD5,
    org.bouncycastle.jcajce.provider.digest.MD5$Mappings,
    org.bouncycastle.jcajce.provider.digest.MD5$Digest,
    org.bouncycastle.jcajce.provider.digest.MD5$HashMac,
    org.bouncycastle.jcajce.provider.digest.RIPEMD160,
    org.bouncycastle.jcajce.provider.digest.RIPEMD160$Mappings,
    org.bouncycastle.jcajce.provider.digest.RIPEMD160$HashMac,
    org.bouncycastle.jcajce.provider.digest.SHA1,
    org.bouncycastle.jcajce.provider.digest.SHA1$Mappings,
    org.bouncycastle.jcajce.provider.digest.SHA1$Digest,
    org.bouncycastle.jcajce.provider.digest.SHA1$HashMac,
    org.bouncycastle.jcajce.provider.digest.SHA256,
    org.bouncycastle.jcajce.provider.digest.SHA256$Mappings,
    org.bouncycastle.jcajce.provider.digest.SHA256$Digest,
    org.bouncycastle.jcajce.provider.digest.SHA256$HashMac,
    org.bouncycastle.jcajce.provider.digest.SHA384,
    org.bouncycastle.jcajce.provider.digest.SHA384$Mappings,
    org.bouncycastle.jcajce.provider.digest.SHA384$Digest,
    org.bouncycastle.jcajce.provider.digest.SHA512,
    org.bouncycastle.jcajce.provider.digest.SHA512$Mappings,
    org.bouncycastle.jcajce.provider.digest.SHA512$Digest,
    org.bouncycastle.jcajce.provider.digest.SHA512$HashMac { <init>(); }

# Ciphers, and ChaCha20's Poly1305
-keep class org.bouncycastle.jcajce.provider.symmetric.AES,
    org.bouncycastle.jcajce.provider.symmetric.AES$Mappings,
    org.bouncycastle.jcajce.provider.symmetric.AES$ECB,
    org.bouncycastle.jcajce.provider.symmetric.ARC4,
    org.bouncycastle.jcajce.provider.symmetric.ARC4$Mappings,
    org.bouncycastle.jcajce.provider.symmetric.ARC4$Base,
    org.bouncycastle.jcajce.provider.symmetric.Blowfish,
    org.bouncycastle.jcajce.provider.symmetric.Blowfish$Mappings,
    org.bouncycastle.jcajce.provider.symmetric.Blowfish$ECB,
    org.bouncycastle.jcajce.provider.symmetric.CAST5,
    org.bouncycastle.jcajce.provider.symmetric.CAST5$Mappings,
    org.bouncycastle.jcajce.provider.symmetric.CAST5$ECB,
    org.bouncycastle.jcajce.provider.symmetric.ChaCha,
    org.bouncycastle.jcajce.provider.symmetric.ChaCha$Mappings,
    org.bouncycastle.jcajce.provider.symmetric.ChaCha$Base,
    org.bouncycastle.jcajce.provider.symmetric.DESede,
    org.bouncycastle.jcajce.provider.symmetric.DESede$Mappings,
    org.bouncycastle.jcajce.provider.symmetric.DESede$ECB,
    org.bouncycastle.jcajce.provider.symmetric.IDEA,
    org.bouncycastle.jcajce.provider.symmetric.IDEA$Mappings,
    org.bouncycastle.jcajce.provider.symmetric.IDEA$ECB,
    org.bouncycastle.jcajce.provider.symmetric.Poly1305,
    org.bouncycastle.jcajce.provider.symmetric.Poly1305$Mappings,
    org.bouncycastle.jcajce.provider.symmetric.Poly1305$Mac,
    org.bouncycastle.jcajce.provider.symmetric.Serpent,
    org.bouncycastle.jcajce.provider.symmetric.Serpent$Mappings,
    org.bouncycastle.jcajce.provider.symmetric.Serpent$ECB,
    org.bouncycastle.jcajce.provider.symmetric.Twofish,
    org.bouncycastle.jcajce.provider.symmetric.Twofish$Mappings,
    org.bouncycastle.jcajce.provider.symmetric.Twofish$ECB { <init>(); }

# Key exchange, keys and signatures
-keep class org.bouncycastle.jcajce.provider.asymmetric.DH$Mappings,
    org.bouncycastle.jcajce.provider.asymmetric.dh.KeyAgreementSpi,
    org.bouncycastle.jcajce.provider.asymmetric.dh.KeyFactorySpi,
    org.bouncycastle.jcajce.provider.asymmetric.dh.KeyPairGeneratorSpi,
    org.bouncycastle.jcajce.provider.asymmetric.DSA$Mappings,
    org.bouncycastle.jcajce.provider.asymmetric.dsa.DSASigner$stdDSA,
    org.bouncycastle.jcajce.provider.asymmetric.dsa.KeyFactorySpi,
    org.bouncycastle.jcajce.provider.asymmetric.EC$Mappings,
    org.bouncycastle.jcajce.provider.asymmetric.ec.AlgorithmParametersSpi,
    org.bouncycastle.jcajce.provider.asymmetric.ec.KeyAgreementSpi$DH,
    org.bouncycastle.jcajce.provider.asymmetric.ec.KeyFactorySpi$EC,
    org.bouncycastle.jcajce.provider.asymmetric.ec.KeyPairGeneratorSpi$EC,
    org.bouncycastle.jcajce.provider.asymmetric.ec.SignatureSpi$ecDSA256,
    org.bouncycastle.jcajce.provider.asymmetric.ec.SignatureSpi$ecDSA384,
    org.bouncycastle.jcajce.provider.asymmetric.ec.SignatureSpi$ecDSA512,
    org.bouncycastle.jcajce.provider.asymmetric.EdEC$Mappings,
    org.bouncycastle.jcajce.provider.asymmetric.edec.KeyAgreementSpi$X25519,
    org.bouncycastle.jcajce.provider.asymmetric.edec.KeyFactorySpi$Ed25519,
    org.bouncycastle.jcajce.provider.asymmetric.edec.KeyFactorySpi$X25519,
    org.bouncycastle.jcajce.provider.asymmetric.edec.KeyPairGeneratorSpi$X25519,
    org.bouncycastle.jcajce.provider.asymmetric.edec.SignatureSpi$Ed25519,
    org.bouncycastle.jcajce.provider.asymmetric.RSA$Mappings,
    org.bouncycastle.jcajce.provider.asymmetric.rsa.DigestSignatureSpi$SHA1,
    org.bouncycastle.jcajce.provider.asymmetric.rsa.DigestSignatureSpi$SHA256,
    org.bouncycastle.jcajce.provider.asymmetric.rsa.DigestSignatureSpi$SHA512,
    org.bouncycastle.jcajce.provider.asymmetric.rsa.KeyFactorySpi { <init>(); }
