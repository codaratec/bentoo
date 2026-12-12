FROM nginx:stable-alpine

COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY public/ /srv/bentoo/public/

RUN ! command -v node && ! command -v npm \
    && test -f /srv/bentoo/public/index.html \
    && test -f /srv/bentoo/public/slides/index.html \
    && test -f /srv/bentoo/public/spaces/index.html \
    && test -f /srv/bentoo/public/dash/index.html \
    && test -f /srv/bentoo/public/type/index.html \
    && test -f /srv/bentoo/public/draw/index.html \
    && test -f /srv/bentoo/public/form/index.html \
    && test -f /srv/bentoo/public/talk/index.html \
    && test -f /srv/bentoo/public/mail/index.html

EXPOSE 80
CMD ["nginx", "-p", "/srv/bentoo/", "-c", "/etc/nginx/nginx.conf", "-g", "daemon off;"]
