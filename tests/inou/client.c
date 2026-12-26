#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <sys/socket.h>
#include <sys/un.h>

static int send_request(const char *message)
{
	int fd = socket(AF_UNIX, SOCK_STREAM, 0);
	struct sockaddr_un addr = { .sun_family = AF_UNIX };
	char reply[1024];
	ssize_t n;

	if (fd < 0)
		return 1;
	strcpy(addr.sun_path, "/run/mechrevo/oem.sock");
	if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) < 0) {
		close(fd);
		return 1;
	}
	if (write(fd, message, strlen(message)) < 0 ||
	    write(fd, "\n", 1) < 0) {
		close(fd);
		return 1;
	}
	n = read(fd, reply, sizeof(reply) - 1);
	close(fd);
	if (n <= 0)
		return 1;
	reply[n] = '\0';
	fputs(reply, stdout);
	return 0;
}

static int send_apply(void)
{
	char json[4096];
	char message[4200];
	int len = snprintf(json, sizeof(json),
			   "{\"version\":1,\"source\":\"qemu\",\"cpu\":[");
	int i;

	for (i = 0; i < 16; i++)
		len += snprintf(json + len, sizeof(json) - len,
				"%s{\"up\":%d,\"down\":%d,\"duty\":%d}",
				i ? "," : "", 40 + i, 30 + i, 30 + i);
	len += snprintf(json + len, sizeof(json) - len, "],\"gpu\":[");
	for (i = 0; i < 16; i++)
		len += snprintf(json + len, sizeof(json) - len,
				"%s{\"up\":%d,\"down\":%d,\"duty\":%d}",
				i ? "," : "", 45 + i, 35 + i, 35 + i);
	snprintf(json + len, sizeof(json) - len, "]}");
	snprintf(message, sizeof(message), "FAN_APPLY %s", json);
	return send_request(message);
}

int main(int argc, char **argv)
{
	if (argc != 2)
		return 2;
	if (!strcmp(argv[1], "apply"))
		return send_apply();
	if (!strcmp(argv[1], "auto"))
		return send_request("FAN_AUTO");
	if (!strcmp(argv[1], "caps"))
		return send_request("FAN_CAPS");
	return send_request(argv[1]);
}
