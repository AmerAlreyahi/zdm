# ZDM Server for ZerOS, and for anybody with Docker. The program comes out of the .deb of the same release, so that both are the same.
# There is no shell and nothing else in it.
FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
ARG TARGETARCH
COPY ${TARGETARCH}/zdm-server /usr/bin/zdm-server
COPY LICENSE /usr/share/doc/zdm-server/copyright
COPY NOTICES.txt /usr/share/doc/zdm-server/NOTICES.txt
# As the files of other apps, so that Jellyfin can read what comes here.
USER 1000:1000
ENV ZDM_HOME=/data ZDM_PAGE=0.0.0.0:7420 ZDM_BEHIND_SIGN_IN=1
EXPOSE 7420 7422 7423
VOLUME /data
ENTRYPOINT ["/usr/bin/zdm-server"]
