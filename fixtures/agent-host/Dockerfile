# A disposable SSH host for tests and demos. install.sh adds Herdr, the demo
# agent homes and the stand-in CLIs once the container runs; start.sh does
# both. Host keys are made when the image is built, so none are kept here.
# sqlite reads the sessions of Grok Build 2; Grok's stand-in has no Node.
FROM alpine:3.20
RUN apk add --no-cache openssh openssh-sftp-server bash curl sqlite \
 && ssh-keygen -A \
 && adduser -D -h /home/xfiles -s /bin/bash xfiles \
 && echo "xfiles:xfiles" | chpasswd
COPY sshd_config /etc/ssh/sshd_config.d/agent-host.conf
EXPOSE 22
CMD ["/usr/sbin/sshd", "-D", "-e"]
